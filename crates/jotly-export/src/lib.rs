//! Exporters: Markdown (with assets folder), HTML, PDF print layout, .enex,
//! and full JSON backup.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use thiserror::Error;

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
    md.push_str(&format!("_Created: {}_\n\n", note.created.to_rfc3339()));
    md.push_str(&format!("_Updated: {}_\n\n", note.updated.to_rfc3339()));
    md.push_str(&note_markdown_body(note));
    md.push('\n');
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
        note_enml_body(note),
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
            note_enml_body(note)
        ));
        body.push_str(&format!(
            "<created>{}</created>\n",
            note.created.to_rfc3339()
        ));
        body.push_str(&format!(
            "<updated>{}</updated>\n",
            note.updated.to_rfc3339()
        ));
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
.content{{word-wrap:break-word}}.content.plain{{white-space:pre-wrap}}
ul[data-type=taskList]{{list-style:none;padding-left:4px}}li[data-checked=true]{{text-decoration:line-through;color:#626d84}}
table{{border-collapse:collapse}}td,th{{border:1px solid #dadee7;padding:4px 8px}}pre{{background:#f3f4f7;padding:8px;border-radius:6px}}
blockquote{{border-left:3px solid #6e8137;margin-left:0;padding-left:12px;color:#444}}mark{{background:#e9f0c8}}
</style>
</head>
<body>
<h1>{}</h1>
<div class="meta">Created: {} | Updated: {}</div>
<div class="content{}">{}</div>
</body>
</html>"#,
        escape_xml(&note.title),
        escape_xml(&note.title),
        note.created.to_rfc3339(),
        note.updated.to_rfc3339(),
        if note_html(note).is_some() {
            ""
        } else {
            " plain"
        },
        note_html(note).unwrap_or_else(|| escape_xml(&note.body_text)),
    );
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, html).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

/// Export a note to PDF. Writes a self-contained, multi-page PDF 1.4 file
/// (Helvetica, US Letter or A4) with the title, dates and wrapped body text.
pub fn export_note_pdf(note: &Note, output_path: &std::path::Path) -> Result<(), ExportError> {
    export_note_pdf_sized(note, output_path, "Letter")
}

/// Same as [`export_note_pdf`] with an explicit page size ("A4" or "Letter").
pub fn export_note_pdf_sized(
    note: &Note,
    output_path: &std::path::Path,
    page_size: &str,
) -> Result<(), ExportError> {
    let (pw, ph) = if page_size.eq_ignore_ascii_case("a4") {
        (595.0_f32, 842.0_f32)
    } else {
        (612.0, 792.0)
    };
    let margin = 56.0_f32;
    let body_size = 11.0_f32;
    let leading = 15.0_f32;
    // Helvetica average glyph width ≈ 0.5em; wrap conservatively.
    let max_chars = ((pw - 2.0 * margin) / (body_size * 0.5)) as usize;

    // Lines: (font_size, bold, text)
    let mut lines: Vec<(f32, bool, String)> = Vec::new();
    lines.push((20.0, true, note.title.clone()));
    lines.push((
        9.0,
        false,
        format!(
            "Created {}  ·  Updated {}",
            note.created.format("%Y-%m-%d %H:%M"),
            note.updated.format("%Y-%m-%d %H:%M")
        ),
    ));
    lines.push((body_size, false, String::new()));
    let text = match note_html(note) {
        Some(h) => html_to_markdown(&h),
        None => note.body_text.clone(),
    };
    for para in text.lines() {
        if para.trim().is_empty() {
            lines.push((body_size, false, String::new()));
            continue;
        }
        let (bold, size, para) = if let Some(rest) = para.strip_prefix("# ") {
            (true, 16.0, rest)
        } else if let Some(rest) = para.strip_prefix("## ") {
            (true, 14.0, rest)
        } else if let Some(rest) = para.strip_prefix("### ") {
            (true, 12.5, rest)
        } else {
            (false, body_size, para)
        };
        let width = ((max_chars as f32) * body_size / size) as usize;
        for w in wrap_text(para, width.max(20)) {
            lines.push((size, bold, w));
        }
    }

    // Paginate.
    let mut pages: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut y = ph - margin;
    for (size, bold, t) in &lines {
        let step = if *size > body_size {
            size * 1.35
        } else {
            leading
        };
        if y - step < margin {
            pages.push(std::mem::take(&mut cur));
            y = ph - margin;
        }
        y -= step;
        if !t.is_empty() {
            cur.push_str(&format!(
                "BT /{} {} Tf {} {} Td ({}) Tj ET\n",
                if *bold { "F2" } else { "F1" },
                size,
                margin,
                y,
                escape_pdf_string(&to_winansi(t))
            ));
        }
    }
    pages.push(cur);

    // Assemble objects: 1 catalog, 2 pages, 3 F1, 4 F2, then (page, content) pairs.
    let mut objs: Vec<String> = Vec::new();
    let n = pages.len();
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        n
    ));
    objs.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    objs.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .into(),
    );
    for (i, content) in pages.iter().enumerate() {
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {} 0 R >>",
            pw, ph, 6 + i * 2
        ));
        objs.push(format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            content
        ));
    }
    let mut out: Vec<u8> = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::with_capacity(objs.len());
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", i + 1, o).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for off in offsets {
        out.extend_from_slice(format!("{:010} 00000 n \n", off).as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{}\n%%EOF\n",
            objs.len() + 1,
            xref
        )
        .as_bytes(),
    );
    if let Some(parent) = output_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| ExportError::Io(e.to_string()))?;
    }
    std::fs::write(output_path, out).map_err(|e| ExportError::Io(e.to_string()))?;
    Ok(())
}

/// Greedy word wrap.
fn wrap_text(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut line = String::new();
    for word in s.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            out.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() || out.is_empty() {
        out.push(line);
    }
    out
}

/// Map text to the WinAnsi subset understood by the base-14 fonts.
fn to_winansi(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\u{2018}' | '\u{2019}' => '\'',
            '\u{201C}' | '\u{201D}' => '"',
            '\u{2013}' | '\u{2014}' => '-',
            '\u{2022}' | '\u{00B7}' => '-',
            '\u{2610}' => '[',
            c if (c as u32) < 0x7F => c,
            _ => '?',
        })
        .collect()
}

/// Rich HTML body of a note, when it was written with the rich-text editor
/// or imported as HTML. Returns `None` for plain-text bodies.
pub fn note_html(note: &Note) -> Option<String> {
    let raw = std::str::from_utf8(&note.body_ydoc).ok()?;
    let t = raw.trim_start();
    if t.starts_with('<') && t.contains('>') {
        Some(jotly_core::sanitize::sanitize(raw))
    } else {
        None
    }
}

/// ENML-compatible (XHTML) body for .enex export.
fn note_enml_body(note: &Note) -> String {
    match note_html(note) {
        Some(h) => to_xhtml(&h).replace("]]>", "]]&gt;"),
        None => escape_xml(&note.body_text).replace('\n', "<br/>"),
    }
}

/// Self-close void tags so the HTML is well-formed XHTML.
fn to_xhtml(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = match after.find('>') {
            Some(e) => e,
            None => {
                out.push_str(after);
                return out;
            }
        };
        let tag = &after[..=end];
        let name: String = tag[1..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if matches!(name.as_str(), "br" | "hr" | "img") && !tag.ends_with("/>") {
            out.push_str(&tag[..tag.len() - 1]);
            out.push_str("/>");
        } else {
            out.push_str(tag);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn note_markdown_body(note: &Note) -> String {
    match note_html(note) {
        Some(h) => html_to_markdown(&h),
        None => note.body_text.clone(),
    }
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let key = format!("{name}=\"");
    let i = lower.find(&key)? + key.len();
    let j = tag[i..].find('"')?;
    Some(tag[i..i + j].to_string())
}

fn unescape(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Small HTML → Markdown converter for the editor's subset of HTML
/// (headings, emphasis, links, lists, task lists, quotes, code, tables, hr).
pub fn html_to_markdown(html: &str) -> String {
    let mut out = String::new();
    let mut list_stack: Vec<(bool, usize)> = Vec::new(); // (ordered, counter)
    let mut task_list = false;
    let mut in_pre = false;
    let mut link_href: Option<String> = None;
    let mut quote = 0usize;
    let mut row_cells = 0usize;
    let mut header_row = false;
    let mut in_cell = false;
    let mut cell_paras = 0usize;
    let mut rest = html;
    let newline = |out: &mut String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
    };
    while !rest.is_empty() {
        if let Some(i) = rest.find('<') {
            let text = &rest[..i];
            if !text.is_empty() {
                let t = unescape(text);
                if in_pre {
                    out.push_str(&t);
                } else if in_cell {
                    out.push_str(&t.replace('\n', " ").replace('|', "\\|"));
                } else {
                    out.push_str(&t.replace('\n', " "));
                }
            }
            let after = &rest[i..];
            let end = match after.find('>') {
                Some(e) => e,
                None => break,
            };
            let tag = &after[..=end];
            rest = &after[end + 1..];
            let closing = tag.starts_with("</");
            let name: String = tag
                .trim_start_matches("</")
                .trim_start_matches('<')
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect::<String>()
                .to_ascii_lowercase();
            match (name.as_str(), closing) {
                ("h1", false) => {
                    newline(&mut out);
                    out.push_str("# ");
                }
                ("h2", false) => {
                    newline(&mut out);
                    out.push_str("## ");
                }
                ("h3", false) => {
                    newline(&mut out);
                    out.push_str("### ");
                }
                ("h4", false) | ("h5", false) | ("h6", false) => {
                    newline(&mut out);
                    out.push_str("#### ");
                }
                ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                    out.push_str("\n\n");
                }
                ("p", false) | ("div", false) if in_cell => {
                    if cell_paras > 0 {
                        out.push_str("<br>");
                    }
                    cell_paras += 1;
                }
                ("p", true) | ("div", true) if in_cell => {}
                ("br", _) if in_cell => out.push_str("<br>"),
                ("p", false) | ("div", false) => {
                    if list_stack.is_empty() {
                        newline(&mut out);
                    }
                    if quote > 0 && list_stack.is_empty() {
                        out.push_str(&"> ".repeat(quote));
                    }
                }
                ("p", true) | ("div", true) => {
                    if list_stack.is_empty() {
                        out.push_str("\n\n");
                    }
                }
                ("br", _) => {
                    out.push('\n');
                    if quote > 0 {
                        out.push_str(&"> ".repeat(quote));
                    }
                }
                ("strong" | "b", _) => out.push_str("**"),
                ("em" | "i", _) => out.push('*'),
                ("s" | "del" | "strike", _) => out.push_str("~~"),
                ("mark", _) => out.push_str("=="),
                ("code", _) if !in_pre => out.push('`'),
                ("pre", false) => {
                    newline(&mut out);
                    out.push_str("```\n");
                    in_pre = true;
                }
                ("pre", true) => {
                    newline(&mut out);
                    out.push_str("```\n\n");
                    in_pre = false;
                }
                ("blockquote", false) => {
                    quote += 1;
                }
                ("blockquote", true) => {
                    quote = quote.saturating_sub(1);
                    out.push('\n');
                }
                ("hr", _) => {
                    newline(&mut out);
                    out.push_str("\n---\n\n");
                }
                ("a", false) => {
                    link_href = attr(tag, "href");
                    out.push('[');
                }
                ("a", true) => {
                    out.push_str(&format!("]({})", link_href.take().unwrap_or_default()));
                }
                ("img", _) => {
                    out.push_str(&format!(
                        "![{}]({})",
                        attr(tag, "alt").unwrap_or_default(),
                        attr(tag, "src").unwrap_or_default()
                    ));
                }
                ("ul", false) => {
                    task_list = tag.contains("taskList");
                    newline(&mut out);
                    list_stack.push((false, 0));
                }
                ("ol", false) => {
                    newline(&mut out);
                    list_stack.push((true, 0));
                }
                ("ul" | "ol", true) => {
                    list_stack.pop();
                    task_list = false;
                    if list_stack.is_empty() {
                        out.push('\n');
                    }
                }
                ("li", false) => {
                    newline(&mut out);
                    let depth = list_stack.len().saturating_sub(1);
                    out.push_str(&"  ".repeat(depth));
                    if let Some(top) = list_stack.last_mut() {
                        if task_list || tag.contains("data-checked") {
                            let checked = attr(tag, "data-checked")
                                .map(|v| v == "true")
                                .unwrap_or(false);
                            out.push_str(if checked { "- [x] " } else { "- [ ] " });
                        } else if top.0 {
                            top.1 += 1;
                            out.push_str(&format!("{}. ", top.1));
                        } else {
                            out.push_str("- ");
                        }
                    }
                }
                ("li", true) => {}
                ("tr", false) => {
                    newline(&mut out);
                    out.push('|');
                    row_cells = 0;
                    header_row = false;
                }
                ("tr", true) => {
                    out.push('\n');
                    if header_row {
                        out.push('|');
                        for _ in 0..row_cells {
                            out.push_str(" --- |");
                        }
                        out.push('\n');
                    }
                }
                ("th", false) => {
                    header_row = true;
                    in_cell = true;
                    cell_paras = 0;
                    out.push(' ');
                }
                ("td", false) => {
                    in_cell = true;
                    cell_paras = 0;
                    out.push(' ');
                }
                ("th" | "td", true) => {
                    in_cell = false;
                    out.push_str(" |");
                    row_cells += 1;
                }
                ("table", false) => {
                    newline(&mut out);
                    out.push('\n');
                }
                ("table", true) => out.push('\n'),
                _ => {}
            }
        } else {
            out.push_str(&unescape(rest));
            break;
        }
    }
    // Collapse 3+ newlines.
    let mut collapsed = String::with_capacity(out.len());
    let mut nl = 0;
    for c in out.chars() {
        if c == '\n' {
            nl += 1;
            if nl <= 2 {
                collapsed.push(c);
            }
        } else {
            nl = 0;
            collapsed.push(c);
        }
    }
    collapsed.trim().to_string()
}

fn safe_filename(title: &str) -> String {
    title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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
    #[test]
    fn tiptap_table_cells_become_single_line_markdown() {
        let html = "<ul><li><p>item</p></li></ul><table><tbody><tr><th><p>a</p></th><th><p>b|c</p></th></tr><tr><td><p>1</p><p>x</p></td><td><p>2</p></td></tr></tbody></table>";
        let md = super::html_to_markdown(html);
        assert!(
            md.contains("- item\n\n| a | b\\|c |\n| --- | --- |\n| 1<br>x | 2 |"),
            "{md}"
        );
    }

    use super::*;
    use tempfile::NamedTempFile;

    fn sample_note() -> Note {
        Note {
            id: uuid::Uuid::now_v7(),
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
        let opts = ExportOptions {
            include_attachments: false,
            embed_images: false,
            pdf_page_size: "A4".into(),
        };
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
        crate::export_json_backup(std::slice::from_ref(&note), &[], &[], file.path()).unwrap();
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
        assert!(pdf.contains("(Test Note) Tj"));
        assert!(pdf.contains("Hello <world> & friends"));
        // xref offsets must point at real objects
        let xref_at: usize = pdf
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pdf[xref_at..].starts_with("xref"));
        let first_obj: usize = pdf[xref_at..].lines().nth(3).unwrap()[..10]
            .parse()
            .unwrap();
        assert!(pdf[first_obj..].starts_with("1 0 obj"));
    }

    fn rich_note() -> Note {
        let mut n = sample_note();
        n.body_ydoc = b"<h2>Plan</h2><p>Some <strong>bold</strong> and <a href=\"https://x.io\">link</a></p><ul data-type=\"taskList\"><li data-checked=\"true\"><p>done</p></li><li data-checked=\"false\"><p>todo</p></li></ul><ol><li><p>one</p></li><li><p>two</p></li></ol><p>a<br>b</p>".to_vec();
        n.body_text = "Plan Some bold and link done todo one two a b".into();
        n
    }

    #[test]
    fn rich_markdown_conversion() {
        let md = html_to_markdown(std::str::from_utf8(&rich_note().body_ydoc).unwrap());
        assert!(md.contains("## Plan"), "{md}");
        assert!(md.contains("**bold**"), "{md}");
        assert!(md.contains("[link](https://x.io)"), "{md}");
        assert!(md.contains("- [x] done"), "{md}");
        assert!(md.contains("- [ ] todo"), "{md}");
        assert!(md.contains("1. one") && md.contains("2. two"), "{md}");
    }

    #[test]
    fn rich_html_and_enex_export() {
        let note = rich_note();
        let file = NamedTempFile::new().unwrap();
        export_note_html(&note, file.path()).unwrap();
        let html = std::fs::read_to_string(file.path()).unwrap();
        assert!(html.contains("<strong>bold</strong>"));
        let file2 = NamedTempFile::new().unwrap();
        export_note_enex(&note, file2.path()).unwrap();
        let enex = std::fs::read_to_string(file2.path()).unwrap();
        assert!(enex.contains("<h2>Plan</h2>"));
        assert!(enex.contains("<br/>") || enex.contains("<br />"), "{enex}");
    }
}
