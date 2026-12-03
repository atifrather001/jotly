use clap::Parser;
use serde::Serialize;
use std::collections::HashMap;
use std::time::Instant;

#[derive(Parser, Debug)]
#[command(author, version, about = "Jotly performance bench harness")]
struct Args {
    /// Path to reference library database
    #[arg(long, default_value = "/tmp/jotly_bench.db")]
    library: std::path::PathBuf,
    /// Fail if any budget regresses > this fraction (default 0.10 = 10%)
    #[arg(long, default_value = "0.10")]
    regression_threshold: f64,
    /// Write report to this path
    #[arg(long, default_value = "bench/report.json")]
    report: std::path::PathBuf,
    /// Seed N notes when the library is empty
    #[arg(long, default_value = "10000")]
    seed_notes: usize,
}

#[derive(Serialize, Clone)]
struct BenchResult {
    name: String,
    measured_ms: f64,
    budget_ms: f64,
    pass: bool,
}

#[derive(Serialize)]
struct Report {
    library: String,
    results: Vec<BenchResult>,
    passed: bool,
}

fn main() {
    let args = Args::parse();
    let mut results: Vec<BenchResult> = Vec::new();

    // Cold start simulation: open DB and list notes.
    let t0 = Instant::now();
    let conn = jotly_store::open(&args.library).expect("open bench db");
    let open_ms = t0.elapsed().as_secs_f64() * 1000.0;
    results.push(BenchResult {
        name: "cold_start_open_db_ms".to_string(),
        measured_ms: open_ms,
        budget_ms: 1000.0,
        pass: open_ms <= 1000.0,
    });

    // Note list query.
    let t0 = Instant::now();
    let repo = jotly_store::NoteRepo::new(&conn);
    let _notes = repo.list().expect("list notes");
    let list_ms = t0.elapsed().as_secs_f64() * 1000.0;
    results.push(BenchResult {
        name: "list_notes_ms".to_string(),
        measured_ms: list_ms,
        budget_ms: 100.0,
        pass: list_ms <= 100.0,
    });

    // Seed a 10k-note library when empty so search is measured at scale.
    if repo.list().map(|n| n.is_empty()).unwrap_or(false) {
        let now = chrono::Utc::now();
        for i in 0..args.seed_notes {
            let _ = repo.insert(&jotly_core::Note {
                id: uuid::Uuid::now_v7(),
                notebook_id: None,
                title: format!("Bench note {i}"),
                body_ydoc: format!("project benchmark body number {i}").into_bytes(),
                body_text: format!("project benchmark body number {i}"),
                created: now,
                updated: now,
                pinned: false,
                encrypted: false,
                source_url: None,
                location: None,
                deleted_at: None,
            });
        }
    }

    // Note create -> save latency (10 notes, averaged).
    let now = chrono::Utc::now();
    let t0 = Instant::now();
    for i in 0..10 {
        let _ = repo.insert(&jotly_core::Note {
            id: uuid::Uuid::now_v7(),
            notebook_id: None,
            title: format!("Save bench {i}"),
            body_ydoc: b"body".to_vec(),
            body_text: "body".to_string(),
            created: now,
            updated: now,
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        });
    }
    let save_ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;
    results.push(BenchResult {
        name: "save_note_ms".to_string(),
        measured_ms: save_ms,
        budget_ms: 100.0,
        pass: save_ms <= 100.0,
    });

    // Sync delta for 10 edits.
    let t0 = Instant::now();
    let mut doc = jotly_sync::NoteDoc::new();
    doc.append("start");
    let sv = doc.state_vector();
    for i in 0..10 {
        doc.append(&format!(" edit {i}"));
    }
    let _delta = doc.encode_update_from(&sv).expect("encode delta");
    let sync_ms = t0.elapsed().as_secs_f64() * 1000.0;
    results.push(BenchResult {
        name: "sync_delta_10_edits_ms".to_string(),
        measured_ms: sync_ms,
        budget_ms: 2000.0,
        pass: sync_ms <= 2000.0,
    });

    // Idle memory (RSS) via `ps`; skipped where unavailable.
    if let Some(rss_mb) = resident_memory_mb() {
        results.push(BenchResult {
            name: "idle_rss_mb".to_string(),
            measured_ms: rss_mb,
            budget_ms: 150.0,
            pass: rss_mb <= 150.0,
        });
    }

    // Full-text search.
    let t0 = Instant::now();
    let _hits = repo.search("project", 50).expect("search");
    let search_ms = t0.elapsed().as_secs_f64() * 1000.0;
    results.push(BenchResult {
        name: "search_10k_notes_ms".to_string(),
        measured_ms: search_ms,
        budget_ms: 100.0,
        pass: search_ms <= 100.0,
    });

    let passed = results.iter().all(|r| r.pass);

    let report = Report {
        library: args.library.display().to_string(),
        results,
        passed,
    };

    if let Some(parent) = args.report.parent() {
        std::fs::create_dir_all(parent).ok();
    }
    let json = serde_json::to_string_pretty(&report).unwrap();
    std::fs::write(&args.report, &json).expect("write report");

    println!("{}", json);
    if !passed {
        eprintln!("BENCH FAILED: one or more budgets exceeded");
        std::process::exit(1);
    }
}

/// Resident set size in MB for this process, where `ps` is available.
fn resident_memory_mb() -> Option<f64> {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    let kb: f64 = String::from_utf8_lossy(&out.stdout).trim().parse().ok()?;
    Some(kb / 1024.0)
}
