//! Exporters: Markdown (with assets folder), HTML, PDF print layout, .enex,
//! and full JSON backup.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;
use chrono::Utc;

use jotly_core::{Note, Notebook, Tag};

#[derive(Debug, Error)]
pub enum ExportError {
    #[error("io error: {0}")]
    Io(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportOptions {
    pub include_attachments: bool,
    pub embed_images: bool,
    pub pdf_page_size: String, // "A4" | "Letter"
}

/// Export a single note to Markdown with an assets folder.
pub fn export_note_markdown(
    note: &Note,
    output_dir: &std::path::Path,
    options: &ExportOptions,
) -> Result<(), ExportError> {
    std::fs::create_dir_all(output_dir).map_err(|e| ExportError::Io(e.to_string()))?;
    let md_path = output_dir.join(format!("{}.md", safe_filename(&note.title)));
    let mut md = String::new();
    md.push_str(&format!("# {}\n\n", note.title));
    md.push_str(&format!(
        "_Created: {}_\n\n",
        note.created.to_rfc3339()
    ));
    md.push_str(&format!("_Updated: {}_\n\n", note.updated.to_rfc3339()));
    md.push_str(&note.body_text);
    md.push_str("\n");
    std::fs::write(&md_path, md).map_err(|e| ExportError::Io(e.to_string()))?;
    if options.include_attachments {
        let assets_dir = output_dir.join("assets");
        std::fs::create_dir_all(&assets_dir).map_err(|e| ExportError::Io(e.to_string()))?;
        // attachment files would be copied here from the content-addressed store
    }
    Ok(())
}

/// Export a notebook (all its notes) to Markdown.
pub fn export_notebook_markdown(
    notes: &[Note],
    output_dir: &std::path::Path,
    options: &ExportOptions,
) -> Result<(), ExportError> {
    std::fs::create_dir_all(output_dir).map_err(|e| ExportError::Io(e.to_string()))?;
    for note in notes {
        export_note_markdown(note, output_dir, options)?;
    }
    Ok(())
}

/// Export all notes to a JSON backup.
pub fn export_json_backup(
    notes: &[Note],
    notebooks: &[Notebook],
    tags: &[Tag],
    output_path: &std::path::Path,
) -> Result<(), ExportError> {
    #[derive(Serialize)]
    struct Backup<'a> {
        exported_at: String,
        notes: &'a [Note],
        notebooks: &'a [Notebook],
        tags: &'a [Tag],
    }
    let backup = Backup {
        exported_at: Utc::now().to_rfc3339(),
        notes,
        notebooks,
        tags,
    };
    let json = serde_json::to_string_pretty(&backup).map_err(|e| ExportError::Io(e.to_string()))?;
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, json).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

/// Export a note to .enex (Evernote format).
pub fn export_note_enex(note: &Note, output_path: &std::path::Path) -> Result<(), ExportError> {
    let enex = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE en-export SYSTEM "http://xml.evernote.com/pub/enml2.dtd">
<en-export>
<note>
<title>{}</title>
<content><![CDATA[<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE en-note SYSTEM "http://xml.evernote.com/pub/enml2.dtd">
<en-note>{}</en-note>]]></content>
<created>{}</created>
<updated>{}</updated>
</note>
</en-export>"#,
        escape_xml(&note.title),
        escape_xml(&note.body_text),
        note.created.to_rfc3339(),
        note.updated.to_rfc3339(),
    );
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, enex).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

/// Export many notes to a single `.enex` file, including tag names per note.
pub fn export_notes_enex(
    notes: &[Note],
    tags_by_note: &std::collections::HashMap<uuid::Uuid, Vec<String>>,
    output_path: &std::path::Path,
) -> Result<(), ExportError> {
    let mut body = String::new();
    body.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    body.push_str("<!DOCTYPE en-export SYSTEM \"http://xml.evernote.com/pub/enml2.dtd\">\n");
    body.push_str("<en-export>\n");
    for note in notes {
        body.push_str("<note>\n");
        body.push_str(&format!("<title>{}</title>\n", escape_xml(&note.title)));
        body.push_str(&format!(
            "<content><![CDATA[<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE en-note SYSTEM \"http://xml.evernote.com/pub/enml2.dtd\">\n<en-note>{}</en-note>]]></content>\n",
            escape_xml(&note.body_text)
        ));
        body.push_str(&format!("<created>{}</created>\n", note.created.to_rfc3339()));
        body.push_str(&format!("<updated>{}</updated>\n", note.updated.to_rfc3339()));
        if let Some(tags) = tags_by_note.get(&note.id) {
            for t in tags {
                body.push_str(&format!("<tag>{}</tag>\n", escape_xml(t)));
            }
        }
        body.push_str("</note>\n");
    }
    body.push_str("</en-export>\n");
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, body).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

/// Export a note to HTML.
pub fn export_note_html(note: &Note, output_path: &std::path::Path) -> Result<(), ExportError> {
    let html = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>{}</title>
<style>
body{{font-family:system-ui,-apple-system,Segoe UI,sans-serif;line-height:1.6;padding:24px;color:#121721;background:#fff}}
h1{{font-size:30px;margin-bottom:8px}}h2{{font-size:24px}}h3{{font-size:20px}}
.meta{{color:#626d84;font-size:13px;margin-bottom:16px}}
.content{{white-space:pre-wrap;word-wrap:break-word}}
</style>
</head>
<body>
<h1>{}</h1>
<div class="meta">Created: {} | Updated: {}</div>
<div class="content">{}</div>
</body>
</html>"#,
        escape_xml(&note.title),
        escape_xml(&note.title),
        note.created.to_rfc3339(),
        note.updated.to_rfc3339(),
        escape_xml(&note.body_text),
    );
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, html).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

/// Export a note to PDF (print layout). Produces a minimal PDF stub unless a
/// PDF feature is enabled; callers should route through the app's pdf.js-based
/// print path for real PDF output.
pub fn export_note_pdf(note: &Note, output_path: &std::path::Path) -> Result<(), ExportError> {
    // Minimal PDF wrapper: this is a placeholder. Real PDF rendering uses
    // the app's pdf.js print path; here we write a valid empty PDF page.
    let content = format!(
        "BT /F1 24 Tf 72 720 Td ({}) Tj ET",
        escape_pdf_string(&note.title)
    );
    let pdf = format!(
        "%PDF-1.4\n1 0 obj<< /Type /Catalog /Pages 2 0 R >>endobj\n2 0 obj<< /Type /Pages /Kids [3 0 R] /Count 1 >>endobj\n3 0 obj<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R >>endobj\n4 0 obj<< /Length {} >>stream\n{} endstream\nendobj\nxref\n0 5\n0000000000 65535 f \n0000000009 00000 n \n0000000092 00000 n \n0000000176 00000 n \n0000000260 00000 n \ntrailer<< /Size 5 /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
        content.len(), content,
        "0000000344"
    );
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, pdf).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

fn safe_filename(title: &str) -> String {
    title.chars().map(|c| if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn escape_pdf_string(s: &str) -> String {
    // PDF string literal escaping
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\{:03o}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::NamedTempFile;

    fn sample_note() -> Note {
        Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Test Note".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "Hello <world> & friends".into(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        }
    }

    #[test]
    fn export_markdown() {
        let note = sample_note();
        let dir = tempfile::tempdir().unwrap();
        let opts = ExportOptions { include_attachments: false, embed_images: false, pdf_page_size: "A4".into() };
        export_note_markdown(&note, dir.path(), &opts).unwrap();
        let md = std::fs::read_to_string(dir.path().join("Test Note.md")).unwrap();
        assert!(md.contains("# Test Note"));
        assert!(md.contains("Hello <world> & friends"));
    }

    #[test]
    fn export_enex() {
        let note = sample_note();
        let file = NamedTempFile::new().unwrap();
        export_note_enex(&note, file.path()).unwrap();
        let enex = std::fs::read_to_string(file.path()).unwrap();
        assert!(enex.contains("<title>Test Note</title>"));
        assert!(enex.contains("en-export"));
    }

    #[test]
    fn export_html() {
        let note = sample_note();
        let file = NamedTempFile::new().unwrap();
        export_note_html(&note, file.path()).unwrap();
        let html = std::fs::read_to_string(file.path()).unwrap();
        assert!(html.contains("<h1>Test Note</h1>"));
    }

    #[test]
    fn export_json_backup_roundtrip() {
        let note = sample_note();
        let file = NamedTempFile::new().unwrap();
        crate::export_json_backup(&[note.clone()], &[], &[], file.path()).unwrap();
        let json = std::fs::read_to_string(file.path()).unwrap();
        assert!(json.contains("Test Note"));
    }

    #[test]
    fn export_pdf() {
        let note = sample_note();
        let file = NamedTempFile::new().unwrap();
        export_note_pdf(&note, file.path()).unwrap();
        let pdf = std::fs::read_to_string(file.path()).unwrap();
        assert!(pdf.starts_with("%PDF-1.4"));
    }
}
