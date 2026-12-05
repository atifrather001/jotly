use clap::Parser;
use jotly_core::{Note, Notebook, Tag};
use jotly_store::{open, NoteRepo};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Parser, Debug)]
#[command(author, version, about = "Jotly reference library seed generator", long_about = None)]
struct Args {
    /// Output database path
    #[arg(long, default_value = "/tmp/jotly_bench.db")]
    output: PathBuf,
    /// Number of notes to generate
    #[arg(long, default_value = "10000")]
    notes: usize,
    /// Number of attachments
    #[arg(long, default_value = "2000")]
    attachments: usize,
    /// Number of PDFs within attachments
    #[arg(long, default_value = "300")]
    pdfs: usize,
    /// Number of images within attachments
    #[arg(long, default_value = "1000")]
    images: usize,
    /// Number of tags
    #[arg(long, default_value = "500")]
    tags: usize,
    /// Number of notebooks
    #[arg(long, default_value = "60")]
    notebooks: usize,
}

fn main() {
    let args = Args::parse();
    let conn = open(&args.output).expect("open db");
    let now = chrono::Utc::now();

    // Notebooks
    let mut nb_ids = Vec::new();
    for i in 0..args.notebooks {
        let id = Uuid::now_v7();
        let nb = Notebook {
            id,
            name: format!("Notebook {}", i + 1),
            stack: if i % 10 == 0 {
                Some(format!("Stack {}", i / 10 + 1))
            } else {
                None
            },
            parent_id: None,
            color: None,
            created: now,
            updated: now,
            deleted_at: None,
        };
        jotly_store::NotebookRepo::new(&conn)
            .insert(&nb)
            .expect("insert notebook");
        nb_ids.push(id);
    }

    // Tags
    let mut tag_ids = Vec::new();
    for i in 0..args.tags {
        let id = Uuid::now_v7();
        let tag = Tag {
            id,
            name: format!("tag-{:03}", i + 1),
            parent_id: if i % 5 == 0 && i > 0 {
                Some(tag_ids[i / 5 - 1])
            } else {
                None
            },
            color: None,
            created: now,
            updated: now,
            deleted_at: None,
        };
        // insert tag via raw sql
        conn.execute(
            "INSERT INTO tags (id,name,parent_id,color,created,updated,deleted_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            rusqlite::params![id.as_bytes(), tag.name, tag.parent_id.map(|i| i.as_bytes().to_vec()), tag.color, tag.created.to_rfc3339(), tag.updated.to_rfc3339(), tag.deleted_at.map(|d| d.to_rfc3339())],
        ).expect("insert tag");
        tag_ids.push(id);
    }

    // Notes
    let note_repo = NoteRepo::new(&conn);
    for i in 0..args.notes {
        let id = Uuid::now_v7();
        let nb = nb_ids[i % nb_ids.len()];
        let title = format!("Note {}", i + 1);
        let body = format!(
            "This is the body of note {}. It contains searchable text about project alpha, meeting notes, and action items. \
             Tag reference tag-{:03}. Created for the Jotly benchmark reference library.",
            i + 1, (i % args.tags) + 1
        );
        let note = Note {
            id,
            notebook_id: Some(nb),
            title,
            body_ydoc: body.as_bytes().to_vec(),
            body_text: body.clone(),
            created: now,
            updated: now,
            pinned: i % 20 == 0,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        note_repo.insert(&note).expect("insert note");
        // attach some tags
        for t in 0..3 {
            let tid = tag_ids[(i * 7 + t) % tag_ids.len()];
            conn.execute(
                "INSERT OR IGNORE INTO note_tags (note_id, tag_id) VALUES (?1, ?2)",
                rusqlite::params![id.as_bytes(), tid.as_bytes()],
            )
            .expect("insert note_tag");
        }
    }

    // Attachments
    for i in 0..args.attachments {
        let id = Uuid::now_v7();
        let kind = if i < args.pdfs {
            "pdf"
        } else if i < args.pdfs + args.images {
            "image"
        } else {
            "other"
        };
        let mime = match kind {
            "pdf" => "application/pdf",
            "image" => "image/png",
            _ => "application/octet-stream",
        };
        let ext = match kind {
            "pdf" => "pdf",
            "image" => "png",
            _ => "bin",
        };
        let hash = format!("blake3:{:x}", i);
        conn.execute(
            "INSERT INTO attachments (id,note_id,hash,mime,size,filename,ocr_text,ocr_status,created) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            rusqlite::params![id.as_bytes(), None::<Vec<u8>>, hash, mime, (1024 * (i % 100 + 1)) as i64, format!("file-{}.{}", i + 1, ext), None::<String>, "pending", now.to_rfc3339()],
        ).expect("insert attachment");
    }

    println!(
        "seeded {} notebooks, {} tags, {} notes, {} attachments",
        args.notebooks, args.tags, args.notes, args.attachments
    );
}
