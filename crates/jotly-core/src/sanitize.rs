//! Allowlist HTML sanitizer for paste / clip / import.
//!
//! Jotly only ever renders a small, safe subset of HTML. This sanitizer strips
//! `<script>`, `<style>`, event-handler attributes, and dangerous URLs, and
//! keeps a fixed allowlist of formatting tags/attributes. It is deliberately
//! conservative: unrecognised tags are dropped (their text content is kept).

/// Tags kept by the sanitizer.
const ALLOWED_TAGS: &[&str] = &[
    "p",
    "br",
    "strong",
    "b",
    "em",
    "i",
    "u",
    "s",
    "strike",
    "del",
    "mark",
    "code",
    "pre",
    "blockquote",
    "hr",
    "a",
    "ul",
    "ol",
    "li",
    "table",
    "thead",
    "tbody",
    "tr",
    "th",
    "td",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "img",
    "span",
    "div",
    "sub",
    "sup",
    "colgroup",
    "col",
];

/// Attributes kept (per tag, but applied globally for simplicity).
const ALLOWED_ATTRS: &[&str] = &[
    "href",
    "src",
    "alt",
    "title",
    "class",
    "colspan",
    "rowspan",
    "data-task",
    "data-type",
    "data-checked",
    "data-color",
    "colwidth",
    "width",
    "height",
    "target",
    "rel",
];

/// Void (self-closing) tags.
fn is_void(tag: &str) -> bool {
    matches!(tag, "br" | "hr" | "img")
}

/// Sanitize HTML, returning safe HTML.
pub fn sanitize(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(lt) = rest.find('<') {
        // Text before the tag.
        out.push_str(&rest[..lt]);
        let after = &rest[lt..];

        // Comments and doctypes are dropped.
        if after.starts_with("<!--") {
            match after.find("-->") {
                Some(end) => {
                    rest = &after[end + 3..];
                }
                None => {
                    break;
                }
            }
            continue;
        }
        if after.starts_with("<!") || after.starts_with("<?") {
            match after.find('>') {
                Some(end) => {
                    rest = &after[end + 1..];
                }
                None => break,
            }
            continue;
        }

        let Some(gt) = find_tag_end(after) else {
            // Unterminated tag: drop the rest as text.
            break;
        };
        let tag_text = &after[1..gt];
        rest = &after[gt + 1..];

        let is_close = tag_text.starts_with('/');
        let content = tag_text
            .trim_start_matches('/')
            .trim_end_matches('/')
            .trim();
        let name_end = content
            .find(|c: char| c.is_whitespace())
            .unwrap_or(content.len());
        let name = content[..name_end].to_ascii_lowercase();
        let attrs_text = &content[name_end..];

        if !ALLOWED_TAGS.contains(&name.as_str()) {
            // Drop the tag (keep surrounding text).
            continue;
        }

        if is_close {
            if !is_void(&name) {
                out.push_str(&format!("</{}>", name));
            }
            continue;
        }

        // Open tag: filter attributes.
        let kept = sanitize_attrs(attrs_text);
        if is_void(&name) {
            out.push_str(&format!("<{}{} />", name, kept));
        } else {
            out.push_str(&format!("<{}{}>", name, kept));
        }
    }

    // Trailing text.
    out.push_str(rest);
    out
}

/// Sanitize the attribute portion of a tag. Returns a leading-space string.
fn sanitize_attrs(attrs: &str) -> String {
    let mut kept = Vec::new();
    let mut rest = attrs.trim();
    while !rest.is_empty() {
        // read attribute name
        let name_end = rest
            .find(|c: char| c.is_whitespace() || c == '=')
            .unwrap_or(rest.len());
        let raw_name = &rest[..name_end];
        rest = rest[name_end..].trim_start();
        let lname = raw_name.to_ascii_lowercase();

        // Reject event handlers and unknown attributes.
        if lname.starts_with("on") || !ALLOWED_ATTRS.contains(&lname.as_str()) {
            // consume an optional value so we don't misparse
            if let Some(v) = rest.strip_prefix('=') {
                rest = strip_attr_value(v).1;
            }
            continue;
        }

        if let Some(v) = rest.strip_prefix('=') {
            let (value, remaining) = strip_attr_value(v);
            rest = remaining;
            if lname == "href" || lname == "src" {
                let lower = value.to_ascii_lowercase();
                if lower.starts_with("javascript:")
                    || lower.starts_with("data:text/html")
                    || lower.starts_with("vbscript:")
                {
                    continue;
                }
            }
            kept.push(format!("{}=\"{}\"", lname, escape_attr(&value)));
        } else {
            kept.push(lname);
        }
    }
    if kept.is_empty() {
        String::new()
    } else {
        format!(" {}", kept.join(" "))
    }
}

/// Given text after `=`, parse a quoted or unquoted value and return
/// (value, remaining-after-value).
fn strip_attr_value(s: &str) -> (String, &str) {
    let s = s.trim_start();
    if let Some(inner) = s.strip_prefix('"') {
        if let Some(end) = inner.find('"') {
            return (inner[..end].to_string(), &inner[end + 1..]);
        }
    }
    if let Some(inner) = s.strip_prefix('\'') {
        if let Some(end) = inner.find('\'') {
            return (inner[..end].to_string(), &inner[end + 1..]);
        }
    }
    let end = s
        .find(|c: char| c.is_whitespace() || c == '>')
        .unwrap_or(s.len());
    (s[..end].to_string(), &s[end..])
}

fn find_tag_end(s: &str) -> Option<usize> {
    // Find '>' respecting quoted attributes.
    let mut quote: Option<char> = None;
    for (i, c) in s.char_indices() {
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                } else if c == '>' {
                    return Some(i);
                }
            }
        }
    }
    None
}

fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_formatting() {
        let out = sanitize("<p>Hello <strong>world</strong></p>");
        assert_eq!(out, "<p>Hello <strong>world</strong></p>");
    }

    #[test]
    fn strips_scripts_and_handlers() {
        let out = sanitize("<p onclick=\"evil()\">x</p><script>alert(1)</script>");
        assert!(!out.contains("onclick"));
        assert!(!out.contains("<script"));
        assert!(out.contains("<p>x</p>"));
    }

    #[test]
    fn strips_javascript_urls() {
        let out = sanitize("<a href=\"javascript:alert(1)\">x</a>");
        assert!(!out.contains("javascript:"));
        assert!(out.contains("<a>x</a>"));
    }

    #[test]
    fn keeps_safe_links_and_images() {
        let out = sanitize(
            "<a href=\"https://example.com\">x</a><img src=\"https://e/x.png\" alt=\"a\" />",
        );
        assert!(out.contains("href=\"https://example.com\""));
        assert!(out.contains("src=\"https://e/x.png\""));
        assert!(out.contains("alt=\"a\""));
    }

    #[test]
    fn drops_unknown_tags_keeps_text() {
        let out = sanitize("<iframe src=\"x\"></iframe>text");
        assert!(!out.contains("iframe"));
        assert!(out.contains("text"));
    }

    #[test]
    fn drops_comments_and_doctype() {
        let out = sanitize("<!DOCTYPE html><!-- hi --><p>x</p>");
        assert!(!out.contains("DOCTYPE"));
        assert!(!out.contains("hi"));
        assert_eq!(out, "<p>x</p>");
    }

    #[test]
    fn preserves_checklist_marker() {
        let out = sanitize("<li data-task=\"true\">done</li>");
        assert!(out.contains("data-task=\"true\""));
    }
}
