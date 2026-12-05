//! Importers for .enex (Evernote export), Markdown folders, HTML and plain text.
//!
//! The only competitor-facing string is the importer label "Import from .enex
//! file" — required for interoperability with the .enex file format.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use base64::Engine;
use jotly_core::{Attachment, Note, NoteTag, Notebook, Tag};

/// The importer label shown in the UI. This is the one permitted competitor
/// reference, denoting the .enex interoperability file format.
pub const ENEX_IMPORT_LABEL: &str = "Import from .enex file";

/// Result of importing a source into the library.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportResult {
    pub notebooks: Vec<Notebook>,
    pub tags: Vec<Tag>,
    pub notes: Vec<Note>,
    pub note_tags: Vec<NoteTag>,
    pub attachments: Vec<Attachment>,
    /// Decoded bytes for `attachments[i]` (same index). Empty when the source
    /// carried no data for that resource.
    pub attachment_bytes: Vec<Vec<u8>>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("parse error: {0}")]
    Parse(String),
    #[error("unsupported format: {0}")]
    Unsupported(String),
    #[error("io error: {0}")]
    Io(String),
    #[error("invalid reference: {0}")]
    InvalidReference(String),
}

/// Import an .enex (Evernote export) XML file.
pub fn import_enex(xml: &str) -> Result<ImportResult, ImportError> {
    // Minimal EnexDocument parsing: extract notes with title, content, created,
    // updated, tags, attachments (resources).
    let mut result = ImportResult::default();

    // roxmltree refuses DTD declarations (enex files carry a DOCTYPE). Strip
    // the DOCTYPE line before parsing; it carries no data we need.
    let cleaned = strip_doctype(xml);
    let doc =
        roxmltree::Document::parse(&cleaned).map_err(|e| ImportError::Parse(e.to_string()))?;

    let root = doc.root_element();
    // Dedupe tags by name across the whole file.
    let mut tag_by_name: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    for note_el in root.descendants().filter(|e| e.tag_name().name() == "note") {
        let title = note_el
            .descendants()
            .find(|e| e.tag_name().name() == "title")
            .and_then(|e| e.text())
            .unwrap_or("Untitled")
            .to_string();
        let content = note_el
            .descendants()
            .find(|e| e.tag_name().name() == "content")
            .and_then(|e| e.text())
            .unwrap_or("")
            .to_string();
        let created = note_el
            .descendants()
            .find(|e| e.tag_name().name() == "created")
            .and_then(|e| e.text())
            .and_then(parse_enex_date)
            .unwrap_or(Utc::now());
        let updated = note_el
            .descendants()
            .find(|e| e.tag_name().name() == "updated")
            .and_then(|e| e.text())
            .and_then(parse_enex_date)
            .unwrap_or(created);

        let note = Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title,
            body_ydoc: enml_to_html(&content).into_bytes(),
            body_text: strip_enex_markup(&content),
            created,
            updated,
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        let note_id = note.id;
        result.notes.push(note);

        // Tags (deduped by name) + note/tag associations.
        for tag_el in note_el
            .descendants()
            .filter(|e| e.tag_name().name() == "tag")
        {
            if let Some(tag_name) = tag_el.text() {
                let name = tag_name.to_string();
                let tag_id = *tag_by_name.entry(name.clone()).or_insert_with(|| {
                    let id = Uuid::now_v7();
                    result.tags.push(Tag {
                        id,
                        name,
                        parent_id: None,
                        color: None,
                        created: Utc::now(),
                        updated: Utc::now(),
                        deleted_at: None,
                    });
                    id
                });
                result.note_tags.push(NoteTag { note_id, tag_id });
            }
        }

        // Resources (attachments) -> attachment records (bytes would be decoded
        // from the base64 resource data by a full importer; metadata is captured
        // here and the hash placeholder is left empty until materialized).
        for res in note_el
            .descendants()
            .filter(|e| e.tag_name().name() == "resource")
        {
            let fname = res
                .descendants()
                .find(|e| e.tag_name().name() == "file-name")
                .and_then(|e| e.text())
                .unwrap_or("attachment")
                .to_string();
            let mime = res
                .descendants()
                .find(|e| e.tag_name().name() == "mime")
                .and_then(|e| e.text())
                .unwrap_or("application/octet-stream")
                .to_string();
            let bytes = res
                .children()
                .find(|e| e.tag_name().name() == "data")
                .and_then(|e| e.text())
                .map(|t| {
                    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
                    base64::engine::general_purpose::STANDARD
                        .decode(compact.as_bytes())
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            let hash = if bytes.is_empty() {
                String::new()
            } else {
                blake3::hash(&bytes).to_hex().to_string()
            };
            let size = bytes.len() as u64;
            result.attachment_bytes.push(bytes);
            result.attachments.push(Attachment {
                id: Uuid::now_v7(),
                note_id: Some(note_id),
                hash,
                mime,
                size: size as _,
                filename: fname,
                ocr_text: None,
                ocr_status: jotly_core::OcrStatus::Pending,
                created: Utc::now(),
            });
        }
    }

    if result.notes.is_empty() {
        return Err(ImportError::Parse("no notes found in .enex file".into()));
    }

    result
        .warnings
        .push(format!("imported {} notes from .enex", result.notes.len()));
    Ok(result)
}

/// Import a folder of Markdown files (with optional YAML front matter).
pub fn import_markdown_folder(files: &[std::path::PathBuf]) -> Result<ImportResult, ImportError> {
    let mut result = ImportResult::default();
    for path in files {
        let content = std::fs::read_to_string(path).map_err(|e| ImportError::Io(e.to_string()))?;
        let (front_matter, body) = split_front_matter(&content);
        let title = fm_string(&front_matter, "title").unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string()
        });
        let notebook = fm_string(&front_matter, "notebook");
        let tags = fm_tags(&front_matter, "tags");

        let note = Note {
            id: Uuid::new_v4(),
            notebook_id: None,
            title,
            body_ydoc: body.as_bytes().to_vec(),
            body_text: body.clone(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        result.notes.push(note);

        if let Some(nb_name) = notebook {
            result.notebooks.push(Notebook {
                id: Uuid::new_v4(),
                name: nb_name,
                stack: None,
                parent_id: None,
                color: None,
                created: Utc::now(),
                updated: Utc::now(),
                deleted_at: None,
            });
        }
        for tag_name in tags {
            result.tags.push(Tag {
                id: Uuid::new_v4(),
                name: tag_name,
                parent_id: None,
                color: None,
                created: Utc::now(),
                updated: Utc::now(),
                deleted_at: None,
            });
        }
    }
    Ok(result)
}

/// Import HTML file(s).
pub fn import_html(html: &str) -> Result<ImportResult, ImportError> {
    let text = strip_html_tags(html);
    let title = extract_title(html).unwrap_or("Untitled".into());
    let note = Note {
        id: Uuid::new_v4(),
        notebook_id: None,
        title,
        body_ydoc: html.as_bytes().to_vec(),
        body_text: text,
        created: Utc::now(),
        updated: Utc::now(),
        pinned: false,
        encrypted: false,
        source_url: None,
        location: None,
        deleted_at: None,
    };
    Ok(ImportResult {
        notes: vec![note],
        ..Default::default()
    })
}

/// Import plain text.
pub fn import_plain_text(title: &str, content: &str) -> ImportResult {
    ImportResult {
        notes: vec![Note {
            id: Uuid::new_v4(),
            notebook_id: None,
            title: title.to_string(),
            body_ydoc: content.as_bytes().to_vec(),
            body_text: content.to_string(),
            created: Utc::now(),
            updated: Utc::now(),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        }],
        ..Default::default()
    }
}

/// Import a folder of PDFs/images as attachments (OCR pending).
pub fn import_media_folder(files: &[std::path::PathBuf]) -> Result<ImportResult, ImportError> {
    let mut result = ImportResult::default();
    for path in files {
        let mime = mime_guess::from_path(path)
            .first()
            .map(|m| m.to_string())
            .unwrap_or_else(|| "application/octet-stream".into());
        let metadata = std::fs::metadata(path).map_err(|e| ImportError::Io(e.to_string()))?;
        let filename = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let hash = blake3_hash_file(path);
        result.attachments.push(Attachment {
            id: Uuid::new_v4(),
            note_id: None,
            hash,
            mime,
            size: metadata.len(),
            filename,
            ocr_text: None,
            ocr_status: jotly_core::OcrStatus::Pending,
            created: Utc::now(),
        });
    }
    Ok(result)
}

fn strip_doctype(xml: &str) -> String {
    // Remove <!DOCTYPE ...> declarations (possibly spanning lines) that
    // roxmltree refuses. Return the rest unchanged.
    let mut out = String::with_capacity(xml.len());
    let mut rest = xml;
    while let Some(start) = rest.find("<!DOCTYPE") {
        out.push_str(&rest[..start]);
        // find the closing '>' of the declaration, respecting an internal subset
        let after = &rest[start..];
        let mut depth = 0i32;
        let mut end_idx = after.len();
        for (i, ch) in after.char_indices() {
            match ch {
                '[' => depth += 1,
                ']' => depth -= 1,
                '>' if depth <= 0 => {
                    end_idx = i + 1;
                    break;
                }
                _ => {}
            }
        }
        rest = &after[end_idx..];
    }
    out.push_str(rest);
    out
}

/// Convert Evernote ENML to the HTML subset the editor understands:
/// drops the XML prolog/DOCTYPE, unwraps `<en-note>`, turns `<en-todo>`
/// lines into task-list items and `<en-media>` into an attachment marker.
pub fn enml_to_html(enml: &str) -> String {
    let mut s = enml.to_string();
    // prolog + doctype
    while let Some(i) = s.find("<?xml") {
        match s[i..].find("?>") {
            Some(j) => s.replace_range(i..i + j + 2, ""),
            None => break,
        }
    }
    while let Some(i) = s.find("<!DOCTYPE") {
        match s[i..].find('>') {
            Some(j) => s.replace_range(i..i + j + 1, ""),
            None => break,
        }
    }
    // en-note wrapper
    if let Some(i) = s.find("<en-note") {
        if let Some(j) = s[i..].find('>') {
            let self_closing = s[i..i + j].ends_with('/');
            s.replace_range(i..i + j + 1, if self_closing { "" } else { "<div>" });
        }
    }
    s = s.replace("</en-note>", "</div>");
    // en-todo → ☐ / ☑ markers (converted to task items below)
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find("<en-todo") {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find('>').map(|e| e + 1).unwrap_or(after.len());
        let tag = &after[..end];
        let checked = tag.contains("checked=\"true\"");
        out.push_str(if checked { "\u{2611} " } else { "\u{2610} " });
        rest = &after[end..];
        if rest.starts_with("</en-todo>") {
            rest = &rest["</en-todo>".len()..];
        }
    }
    out.push_str(rest);
    // <div>☐ text</div>  →  task list item
    let mut s = String::with_capacity(out.len());
    let mut rest = out.as_str();
    loop {
        let a = rest.find("<div>\u{2610} ");
        let b = rest.find("<div>\u{2611} ");
        let i = match (a, b) {
            (Some(x), Some(y)) => x.min(y),
            (Some(x), None) | (None, Some(x)) => x,
            _ => break,
        };
        let checked = rest[i + 5..].starts_with('\u{2611}');
        let body_start = i + 5 + '\u{2610}'.len_utf8() + 1;
        let close = match rest[body_start..].find("</div>") {
            Some(c) => body_start + c,
            None => break,
        };
        let inner = &rest[body_start..close];
        if inner.contains("<div") {
            s.push_str(&rest[..body_start]);
            rest = &rest[body_start..];
            continue;
        }
        s.push_str(&rest[..i]);
        s.push_str(&format!("<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"{}\"><p>{}</p></li></ul>", checked, inner));
        rest = &rest[close + 6..];
    }
    s.push_str(rest);
    // adjacent task lists merge
    let s = s.replace("</ul><ul data-type=\"taskList\">", "");
    // en-media → marker
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find("<en-media") {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find('>').map(|e| e + 1).unwrap_or(after.len());
        let tag = &after[..end];
        let kind = tag
            .split("type=\"")
            .nth(1)
            .and_then(|t| t.split('"').next())
            .unwrap_or("file");
        out.push_str(&format!("<p><em>[Attachment: {}]</em></p>", kind));
        rest = &after[end..];
        if rest.starts_with("</en-media>") {
            rest = &rest["</en-media>".len()..];
        }
    }
    out.push_str(rest);
    out.trim().to_string()
}

fn strip_enex_markup(content: &str) -> String {
    // Very light strip of enmarkup tags for body_text.
    let mut out = String::new();
    let mut in_tag = false;
    for ch in content.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    // collapse whitespace
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_title(html: &str) -> Option<String> {
    let lower = html.to_lowercase();
    let start = lower.find("<title>")?;
    let end = lower[start..].find("</title>")?;
    Some(html[start + 7..start + end].trim().to_string())
}

fn split_front_matter(content: &str) -> (serde_json::Map<String, serde_json::Value>, String) {
    let mut map = serde_json::Map::new();
    let body = if content.starts_with("---\n") || content.starts_with("---\r\n") {
        let end = content[4..]
            .find("---\n")
            .or_else(|| content[4..].find("---\r\n"))
            .map(|i| i + 4)
            .unwrap_or(0);
        let fm = &content[4..4 + end];
        if let Ok(serde_yaml::Value::Mapping(m)) = serde_yaml::from_str::<serde_yaml::Value>(fm) {
            for (k, v) in m {
                let key = match k {
                    serde_yaml::Value::String(s) => s.clone(),
                    serde_yaml::Value::Number(n) => {
                        if let Some(i) = n.as_i64() {
                            i.to_string()
                        } else if let Some(f) = n.as_f64() {
                            f.to_string()
                        } else {
                            String::new()
                        }
                    }
                    serde_yaml::Value::Bool(b) => b.to_string(),
                    serde_yaml::Value::Null => String::new(),
                    serde_yaml::Value::Tagged(_) => String::new(),
                    other => format!("{:?}", other),
                };
                map.insert(key, serde_yaml_to_json(&v));
            }
        }
        content[4 + end..].to_string()
    } else {
        content.to_string()
    };
    (map, body)
}

/// Get a string value from front matter, converting serde_json values to strings.
fn fm_string(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    map.get(key).and_then(|v| match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Null => None,
        other => Some(other.to_string()),
    })
}

/// Get a comma-separated list of strings from front matter.
fn fm_tags(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Vec<String> {
    match map.get(key) {
        Some(serde_json::Value::String(s)) => s
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(serde_json::Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| match v {
                serde_json::Value::String(s) => Some(s.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn serde_yaml_to_json(v: &serde_yaml::Value) -> serde_json::Value {
    match v {
        serde_yaml::Value::Null => serde_json::Value::Null,
        serde_yaml::Value::Bool(b) => serde_json::Value::Bool(*b),
        serde_yaml::Value::Tagged(_) => serde_json::Value::Null,
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                serde_json::Value::Number(serde_json::Number::from(i))
            } else if let Some(f) = n.as_f64() {
                serde_json::Number::from_f64(f)
                    .map(serde_json::Value::Number)
                    .unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::Value::Null
            }
        }
        serde_yaml::Value::String(s) => serde_json::Value::String(s.clone()),
        serde_yaml::Value::Sequence(seq) => {
            serde_json::Value::Array(seq.iter().map(serde_yaml_to_json).collect())
        }
        serde_yaml::Value::Mapping(map) => serde_json::Value::Object(
            map.iter()
                .map(|(k, v)| {
                    let key = match k {
                        serde_yaml::Value::String(s) => s.clone(),
                        serde_yaml::Value::Number(n) => {
                            if let Some(i) = n.as_i64() {
                                i.to_string()
                            } else if let Some(f) = n.as_f64() {
                                f.to_string()
                            } else {
                                String::new()
                            }
                        }
                        serde_yaml::Value::Bool(b) => b.to_string(),
                        serde_yaml::Value::Null => String::new(),
                        serde_yaml::Value::Tagged(_) => String::new(),
                        other => format!("{:?}", other),
                    };
                    (key, serde_yaml_to_json(v))
                })
                .collect(),
        ),
    }
}

fn parse_enex_date(s: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    // Evernote format: 20210101T120000Z
    chrono::DateTime::parse_from_str(s, "%Y%m%dT%H%M%SZ")
        .ok()
        .map(|d| d.with_timezone(&Utc))
        .or_else(|| {
            chrono::DateTime::parse_from_rfc3339(s)
                .ok()
                .map(|d| d.with_timezone(&Utc))
        })
}

fn blake3_hash_file(path: &std::path::Path) -> String {
    use std::io::Read;
    let mut file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(_) => return String::new(),
    };
    let mut hasher = blake3::Hasher::new();
    let mut buf = [0u8; 8192];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let _ = hasher.update(&buf[..n]);
            }
            Err(_) => break,
        }
    }
    hasher.finalize().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENEX_SAMPLE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE en-export SYSTEM "http://xml.evernote.com/pub/enml2.dtd">
<en-export>
<note>
<title>Sample Note</title>
<content><![CDATA[Hello <b>world</b>]]></content>
<created>20210101T120000Z</created>
<updated>20210102T120000Z</updated>
<tag>work</tag>
<tag>project</tag>
</note>
</en-export>"#;

    #[test]
    fn import_enex_sample() {
        let result = import_enex(ENEX_SAMPLE).unwrap();
        assert_eq!(result.notes.len(), 1);
        assert_eq!(result.notes[0].title, "Sample Note");
        assert_eq!(result.notes[0].body_text, "Hello world");
        assert_eq!(result.tags.len(), 2);
        assert!(result
            .warnings
            .iter()
            .any(|w| w.contains("imported 1 notes")));
    }

    #[test]
    fn import_markdown_folder_test() {
        let result = import_markdown_folder(&[std::path::PathBuf::from("/tmp/a.md")]).unwrap_err(); // file doesn't exist -> Io error expected
        assert!(matches!(result, ImportError::Io(_)));
    }

    #[test]
    fn import_plain_text_basic() {
        let result = import_plain_text("Note", "content here");
        assert_eq!(result.notes.len(), 1);
        assert_eq!(result.notes[0].title, "Note");
        assert_eq!(result.notes[0].body_text, "content here");
    }
}
