//! Loopback web-clipper channel.
//!
//! The browser extension talks to the desktop app over `127.0.0.1:<random port>`.
//! Every request must carry a per-install `X-Jotly-Token` and an extension
//! `Origin`; anything else is rejected before any note is created.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use jotly_core::{Attachment, EntityId, Note, OcrStatus};
use jotly_store::{open, AttachmentRepo, BlobStore, NoteRepo};

/// Shared clipper state.
#[derive(Clone)]
pub struct ClipState {
    pub token: Arc<String>,
    pub db_path: PathBuf,
    pub blob_root: PathBuf,
}

/// A running clipper server handle.
pub struct ClipperServer {
    pub addr: SocketAddr,
    pub token: String,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub ok: bool,
    pub service: &'static str,
}

#[derive(Debug, Deserialize)]
pub struct PairRequest {
    pub code: String,
}

#[derive(Debug, Serialize)]
pub struct PairResponse {
    pub ok: bool,
    pub token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ClipImage {
    pub filename: String,
    pub mime: String,
    /// Base64-encoded bytes (fetched by the extension, never hotlinked).
    pub data: String,
}

#[derive(Debug, Deserialize)]
pub struct ClipRequest {
    /// article | full | selection | bookmark | screenshot
    pub mode: String,
    pub title: String,
    pub url: String,
    pub text: String,
    pub html: Option<String>,
    pub notebook_id: Option<String>,
    pub tags: Option<Vec<String>>,
    pub comment: Option<String>,
    pub images: Option<Vec<ClipImage>>,
    pub clipped_at: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ClipResponse {
    pub ok: bool,
    pub note_id: String,
    pub attachments: usize,
}

/// Whether an Origin header belongs to a supported browser extension.
pub fn origin_allowed(origin: Option<&str>) -> bool {
    match origin {
        None => false,
        Some(o) => {
            o.starts_with("chrome-extension://")
                || o.starts_with("moz-extension://")
                || o.starts_with("safari-web-extension://")
                || o.starts_with("safari-extension://")
        }
    }
}

fn token_ok(headers: &HeaderMap, expected: &str) -> bool {
    match headers.get("x-jotly-token").and_then(|v| v.to_str().ok()) {
        Some(t) => {
            // length-safe constant-time-ish comparison
            let a = t.as_bytes();
            let b = expected.as_bytes();
            if a.len() != b.len() {
                return false;
            }
            a.iter().zip(b.iter()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
        }
        None => false,
    }
}

fn unauthorized(msg: &str) -> axum::response::Response {
    (StatusCode::UNAUTHORIZED, Json(serde_json::json!({ "error": msg }))).into_response()
}

fn forbidden(msg: &str) -> axum::response::Response {
    (StatusCode::FORBIDDEN, Json(serde_json::json!({ "error": msg }))).into_response()
}

/// Build the clipper router. Public for tests.
pub fn router(state: ClipState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/pair", post(pair))
        .route("/clip", post(clip))
        .with_state(state)
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { ok: true, service: "jotly-clipper" })
}

async fn pair(State(state): State<ClipState>, Json(req): Json<PairRequest>) -> impl IntoResponse {
    // The pairing code is the token prefix (shown once in Settings).
    let expected = state.token.as_str().get(..8).unwrap_or("");
    if !expected.is_empty() && req.code.trim() == expected {
        (StatusCode::OK, Json(PairResponse { ok: true, token: Some((*state.token).clone()) }))
    } else {
        (StatusCode::UNAUTHORIZED, Json(PairResponse { ok: false, token: None }))
    }
}

async fn clip(
    State(state): State<ClipState>,
    headers: HeaderMap,
    Json(req): Json<ClipRequest>,
) -> axum::response::Response {
    // Origin allowlist: only browser extensions may call us.
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if !origin_allowed(origin) {
        return forbidden("origin not allowed");
    }
    // Per-install token.
    if !token_ok(&headers, &state.token) {
        return unauthorized("invalid or missing token");
    }
    if req.title.trim().is_empty() && req.text.trim().is_empty() {
        return (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": "empty clip" }))).into_response();
    }

    match persist_clip(&state, &req) {
        Ok((note_id, attachments)) => (
            StatusCode::OK,
            Json(ClipResponse { ok: true, note_id: note_id.to_string(), attachments }),
        )
            .into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(serde_json::json!({ "error": e }))).into_response(),
    }
}

fn persist_clip(state: &ClipState, req: &ClipRequest) -> Result<(Uuid, usize), String> {
    let conn = open(&state.db_path).map_err(|e| e.to_string())?;
    let note_repo = NoteRepo::new(&conn);
    let att_repo = AttachmentRepo::new(&conn);
    let blobs = BlobStore::new(&state.blob_root).map_err(|e| e.to_string())?;

    let now = chrono::Utc::now();
    let mut body = req.text.clone();
    if let Some(comment) = &req.comment {
        if !comment.trim().is_empty() {
            body.push_str("\n\n---\n");
            body.push_str(comment);
        }
    }
    let note_id = EntityId::now_v7();
    let note = Note {
        id: note_id,
        notebook_id: req.notebook_id.as_deref().and_then(|s| Uuid::parse_str(s).ok()),
        title: if req.title.trim().is_empty() { "Clipped page".to_string() } else { req.title.clone() },
        body_ydoc: body.as_bytes().to_vec(),
        body_text: body,
        created: now,
        updated: now,
        pinned: false,
        encrypted: false,
        source_url: Some(req.url.clone()),
        location: Some(format!("clipped:{}", req.clipped_at.clone().unwrap_or_else(|| now.to_rfc3339()))),
        deleted_at: None,
    };
    note_repo.insert(&note).map_err(|e| e.to_string())?;

    let mut stored = 0usize;
    for img in req.images.iter().flatten() {
        let bytes = match STANDARD.decode(&img.data) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let blob = match blobs.put_bytes(&bytes) {
            Ok(b) => b,
            Err(_) => continue,
        };
        let att = Attachment {
            id: EntityId::now_v7(),
            note_id: Some(note_id),
            hash: blob.hash,
            mime: img.mime.clone(),
            size: blob.size,
            filename: img.filename.clone(),
            ocr_text: None,
            ocr_status: if img.mime.starts_with("image/") { OcrStatus::Pending } else { OcrStatus::Skipped },
            created: now,
        };
        if att_repo.insert(&att).is_ok() {
            stored += 1;
        }
    }
    Ok((note_id, stored))
}

/// Start the loopback clipper server on an OS-assigned port.
pub fn start(db_path: PathBuf, blob_root: PathBuf, token: String) -> Result<ClipperServer, String> {
    let state = ClipState { token: Arc::new(token.clone()), db_path, blob_root };
    let app = router(state);

    // Bind synchronously so the caller learns the port immediately.
    let std_listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    std_listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let addr = std_listener.local_addr().map_err(|e| e.to_string())?;

    std::thread::Builder::new()
        .name("jotly-clipper".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(_) => return,
            };
            rt.block_on(async move {
                let listener = match tokio::net::TcpListener::from_std(std_listener) {
                    Ok(l) => l,
                    Err(_) => return,
                };
                let _ = axum::serve(listener, app).await;
            });
        })
        .map_err(|e| e.to_string())?;

    Ok(ClipperServer { addr, token })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Method, Request};
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    fn test_state(dir: &std::path::Path) -> ClipState {
        ClipState {
            token: Arc::new("testtoken123456".into()),
            db_path: dir.join("jotly.db"),
            blob_root: dir.join("blobs-root"),
        }
    }

    async fn call(app: &Router, method: Method, uri: &str, origin: Option<&str>, token: Option<&str>, body: serde_json::Value) -> (StatusCode, serde_json::Value) {
        let mut b = Request::builder().method(method).uri(uri).header("content-type", "application/json");
        if let Some(o) = origin { b = b.header("origin", o); }
        if let Some(t) = token { b = b.header("x-jotly-token", t); }
        let resp = app.clone().oneshot(b.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null))
    }

    #[tokio::test]
    async fn rejects_missing_and_invalid_token() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let clip = serde_json::json!({ "mode": "article", "title": "T", "url": "https://e/x", "text": "body" });

        let (status, _) = call(&app, Method::POST, "/clip", Some("chrome-extension://abc"), None, clip.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = call(&app, Method::POST, "/clip", Some("chrome-extension://abc"), Some("wrong"), clip.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn rejects_disallowed_origins() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let clip = serde_json::json!({ "mode": "article", "title": "T", "url": "https://e/x", "text": "body" });

        // No origin.
        let (status, _) = call(&app, Method::POST, "/clip", None, Some("testtoken123456"), clip.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // Web page origin, not an extension.
        let (status, _) = call(&app, Method::POST, "/clip", Some("https://evil.example"), Some("testtoken123456"), clip.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn valid_clip_creates_note_with_attachment() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let clip = serde_json::json!({
            "mode": "article",
            "title": "Clipped article",
            "url": "https://example.com/post",
            "text": "Article body",
            "comment": "saved for later",
            "images": [{
                "filename": "hero.png",
                "mime": "image/png",
                "data": STANDARD.encode(b"fake-png-bytes")
            }]
        });

        let (status, body) = call(&app, Method::POST, "/clip", Some("chrome-extension://abc"), Some("testtoken123456"), clip).await;
        assert_eq!(status, StatusCode::OK, "clip failed: {body:?}");
        assert_eq!(body["ok"], true);
        assert_eq!(body["attachments"], 1);

        // The note exists with source_url and clipped date.
        let conn = open(&dir.path().join("jotly.db")).unwrap();
        let notes = NoteRepo::new(&conn).list().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "Clipped article");
        assert_eq!(notes[0].source_url.as_deref(), Some("https://example.com/post"));
        assert!(notes[0].location.as_deref().unwrap().starts_with("clipped:"));
        assert!(notes[0].body_text.contains("saved for later"));

        let atts = AttachmentRepo::new(&conn).list_for_note(notes[0].id).unwrap();
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0].filename, "hero.png");
        assert_eq!(atts[0].mime, "image/png");
    }

    #[tokio::test]
    async fn pair_requires_correct_code() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let (status, body) = call(&app, Method::POST, "/pair", None, None, serde_json::json!({ "code": "testtoke" })).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["ok"], true);

        let (status, _) = call(&app, Method::POST, "/pair", None, None, serde_json::json!({ "code": "nope" })).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn origin_allowlist_logic() {
        assert!(origin_allowed(Some("chrome-extension://abcdef")));
        assert!(origin_allowed(Some("moz-extension://abcdef")));
        assert!(origin_allowed(Some("safari-web-extension://abcdef")));
        assert!(!origin_allowed(Some("https://example.com")));
        assert!(!origin_allowed(None));
    }
}
