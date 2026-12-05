//! OCR adapters and background pipeline.
//!
//! macOS uses Apple Vision (via a native bridge), Windows uses Windows.Media.Ocr.
//! Both run in a bounded low-priority worker. The pipeline is engine-agnostic:
//! callers plug in an [`OcrEngine`], the [`OcrQueue`] runs jobs on one worker
//! thread, and results are written back to the attachment row (`ocr_text`,
//! `ocr_status`).
//!
//! PDF text extraction is pure Rust (via `pdf-extract`) and used to index
//! text-bearing PDFs; image-only pages are routed to the OCR engine.

use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Result of OCR on a single image/document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrResult {
    pub text: String,
    pub language: Option<String>,
    /// Per-word bounding boxes for hit-box rendering over search hits.
    pub words: Vec<OcrWord>,
    pub confidence: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrWord {
    pub text: String,
    /// Bounding box in image pixels: [x0, y0, x1, y1].
    pub bbox: [i32; 4],
    pub confidence: f32,
}

/// Status of an OCR job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OcrJobStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
}

/// An OCR job attached to an attachment.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrJob {
    pub attachment_id: uuid::Uuid,
    pub image_path: std::path::PathBuf,
    pub status: OcrJobStatus,
    pub result: Option<OcrResult>,
    pub error: Option<String>,
    pub created: chrono::DateTime<chrono::Utc>,
    pub finished: Option<chrono::DateTime<chrono::Utc>>,
}

impl OcrJob {
    pub fn new(attachment_id: uuid::Uuid, image_path: std::path::PathBuf) -> Self {
        Self {
            attachment_id,
            image_path,
            status: OcrJobStatus::Queued,
            result: None,
            error: None,
            created: chrono::Utc::now(),
            finished: None,
        }
    }
}

/// Platform OCR capability.
pub trait OcrEngine: Send + Sync {
    fn name(&self) -> &str;
    fn is_available(&self) -> bool;
    fn ocr(&self, image_path: &std::path::Path) -> Result<OcrResult, OcrError>;
}

#[derive(Debug, Error)]
pub enum OcrError {
    #[error("engine unavailable: {0}")]
    Unavailable(String),
    #[error("decode error: {0}")]
    Decode(String),
    #[error("engine error: {0}")]
    Engine(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("pdf error: {0}")]
    Pdf(String),
}

/// Stub engine used when no platform OCR is compiled (tests / Linux).
pub struct StubOcrEngine;

impl OcrEngine for StubOcrEngine {
    fn name(&self) -> &str {
        "stub"
    }
    fn is_available(&self) -> bool {
        false
    }
    fn ocr(&self, _image_path: &std::path::Path) -> Result<OcrResult, OcrError> {
        Err(OcrError::Unavailable(
            "no platform OCR engine compiled".into(),
        ))
    }
}

/// Deterministic engine for tests: returns the file stem as the recognised
/// text and a fixed bounding box, so the indexing/hit-box flow is verifiable.
pub struct MockOcrEngine;

impl OcrEngine for MockOcrEngine {
    fn name(&self) -> &str {
        "mock"
    }
    fn is_available(&self) -> bool {
        true
    }
    fn ocr(&self, image_path: &std::path::Path) -> Result<OcrResult, OcrError> {
        let text = image_path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let words = text
            .split_whitespace()
            .enumerate()
            .map(|(i, w)| OcrWord {
                text: w.to_string(),
                bbox: [i as i32 * 10, 0, i as i32 * 10 + 8, 12],
                confidence: 0.99,
            })
            .collect();
        Ok(OcrResult {
            text: text.clone(),
            language: Some("en".into()),
            words,
            confidence: 0.99,
        })
    }
}

/// Extract text from a PDF file (pure Rust). Returns an empty string for
/// image-only PDFs (which should then be routed to the OCR engine).
pub fn extract_pdf_text(path: &std::path::Path) -> Result<String, OcrError> {
    pdf_extract::extract_text(path).map_err(|e| OcrError::Pdf(e.to_string()))
}

/// Turn OCR/PDF text into a searchable blob (single spaces, trimmed).
pub fn normalize_text(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A bounded OCR queue with a single low-priority worker thread.
pub struct OcrQueue {
    tx: Option<SyncSender<OcrJob>>,
    job_tx: Sender<OcrJob>, // status broadcast
    paused: Arc<Mutex<bool>>,
    handle: Option<thread::JoinHandle<()>>,
}

impl OcrQueue {
    /// Create a queue with capacity `cap`. `engine` runs each job. Results are
    /// available on the returned receiver for the app to persist.
    pub fn new(engine: Box<dyn OcrEngine>, cap: usize) -> (Self, Receiver<OcrJob>) {
        let (tx, rx) = mpsc::sync_channel::<OcrJob>(cap.max(1));
        let (job_tx, job_rx) = mpsc::channel::<OcrJob>();
        let job_tx_worker = job_tx.clone();
        let paused = Arc::new(Mutex::new(false));
        let paused_worker = paused.clone();
        let handle = thread::Builder::new()
            .name("jotly-ocr".into())
            .spawn(move || run_worker(engine, rx, job_tx_worker, paused_worker))
            .ok();
        (
            Self {
                tx: Some(tx),
                job_tx,
                paused,
                handle,
            },
            job_rx,
        )
    }

    /// Enqueue a job. Returns false when the queue is full (caller backpressures).
    pub fn enqueue(&self, job: OcrJob) -> bool {
        match self.tx.as_ref() {
            Some(tx) => tx.try_send(job).is_ok(),
            None => false,
        }
    }

    /// Pause processing (e.g. on battery low). Jobs stay queued.
    pub fn set_paused(&self, paused: bool) {
        *self.paused.lock().unwrap() = paused;
    }

    /// Whether the worker is paused.
    pub fn is_paused(&self) -> bool {
        *self.paused.lock().unwrap()
    }

    /// Subscribe to job completion events.
    pub fn status_events(&self) -> Sender<OcrJob> {
        self.job_tx.clone()
    }
}

impl Drop for OcrQueue {
    fn drop(&mut self) {
        // Close the job channel *before* joining so the worker's `recv()`
        // unblocks and the thread exits.
        self.tx.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_worker(
    engine: Box<dyn OcrEngine>,
    rx: Receiver<OcrJob>,
    job_tx: Sender<OcrJob>,
    paused: Arc<Mutex<bool>>,
) {
    while let Ok(mut job) = rx.recv() {
        // Pause: wait until resumed (or channel closes).
        while *paused.lock().unwrap() {
            thread::sleep(Duration::from_millis(100));
        }
        job.status = OcrJobStatus::Running;
        match engine.ocr(&job.image_path) {
            Ok(res) => {
                job.status = OcrJobStatus::Completed;
                job.result = Some(res);
            }
            Err(e) => {
                job.status = OcrJobStatus::Failed;
                job.error = Some(e.to_string());
            }
        }
        job.finished = Some(chrono::Utc::now());
        let _ = job_tx.send(job);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_default_status() {
        let job = OcrJob::new(uuid::Uuid::now_v7(), std::path::PathBuf::from("/x.png"));
        assert_eq!(job.status, OcrJobStatus::Queued);
        assert!(job.result.is_none());
    }

    #[test]
    fn mock_engine_returns_stem_and_words() {
        let engine = MockOcrEngine;
        let res = engine
            .ocr(std::path::Path::new("/tmp/Scan Receipt 01.png"))
            .unwrap();
        assert_eq!(res.text, "Scan Receipt 01");
        assert_eq!(res.words.len(), 3);
        assert_eq!(res.words[1].text, "Receipt");
    }

    #[test]
    fn queue_runs_jobs_and_reports() {
        let (queue, rx) = OcrQueue::new(Box::new(MockOcrEngine), 4);
        let id = uuid::Uuid::now_v7();
        assert!(queue.enqueue(OcrJob::new(
            id,
            std::path::PathBuf::from("/tmp/receipt text.png")
        )));
        let mut completed = false;
        for _ in 0..100 {
            if let Ok(job) = rx.recv_timeout(Duration::from_millis(50)) {
                assert_eq!(job.attachment_id, id);
                assert_eq!(job.status, OcrJobStatus::Completed);
                assert_eq!(job.result.unwrap().text, "receipt text");
                completed = true;
                break;
            }
        }
        assert!(completed, "OCR job did not complete");
    }

    #[test]
    fn queue_pause_blocks_processing() {
        let (queue, rx) = OcrQueue::new(Box::new(MockOcrEngine), 4);
        queue.set_paused(true);
        assert!(queue.is_paused());
        assert!(queue.enqueue(OcrJob::new(
            uuid::Uuid::now_v7(),
            std::path::PathBuf::from("/tmp/x.png")
        )));
        // Should not complete while paused.
        assert!(rx.recv_timeout(Duration::from_millis(150)).is_err());
        queue.set_paused(false);
        assert!(rx.recv_timeout(Duration::from_millis(1000)).is_ok());
    }

    #[test]
    fn normalize_text_collapses_whitespace() {
        assert_eq!(normalize_text("  a   b\n c "), "a b c");
    }
}
