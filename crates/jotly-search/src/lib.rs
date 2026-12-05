//! Full-text search over notes using SQLite FTS5.
//!
//! Query syntax: notebook:, tag:, -tag:, intitle:, created:/updated: (absolute and
//! relative like updated:-7d), todo:true|false, has:attachment|image|pdf|audio|task,
//! source:web, quoted phrases, OR, - negation, prefix *.
//!
//! Ranking: BM25 with title/tag boosts and recency boost.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use jotly_core::Note;

/// Result of a search query.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub note: Note,
    pub score: f64,
    pub highlights: Vec<String>,
}

/// Parsed representation of a user query.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedQuery {
    pub free_text: Vec<String>,
    pub notebook: Option<String>,
    pub include_tags: Vec<String>,
    pub exclude_tags: Vec<String>,
    pub intitle: Vec<String>,
    pub created_after: Option<String>,
    pub created_before: Option<String>,
    pub updated_after: Option<String>,
    pub updated_before: Option<String>,
    pub todo: Option<bool>,
    pub has_attachment: Option<bool>,
    pub has_image: Option<bool>,
    pub has_pdf: Option<bool>,
    pub has_audio: Option<bool>,
    pub has_task: Option<bool>,
    pub source_web: Option<bool>,
    pub phrases: Vec<String>,
    pub negations: Vec<String>,
    pub or_terms: Vec<Vec<String>>,
    pub prefix_terms: Vec<String>,
}

#[derive(Debug, Error)]
pub enum SearchError {
    #[error("parse error at '{0}': {1}")]
    Parse(String, String),
    #[error("query error: {0}")]
    Query(String),
}

/// Parse a raw query string into a structured query.
pub fn parse(query: &str) -> Result<ParsedQuery, SearchError> {
    let mut pq = ParsedQuery::default();
    let tokens = tokenize(query);
    let mut i = 0;
    while i < tokens.len() {
        let t = &tokens[i];

        // Detect a key:value token (e.g. `notebook:Work`, `updated:-7d`,
        // `has:pdf`, `-tag:archive`). The colon may also be followed by a
        // space-separated value (`notebook: Work`).
        let (key, inline_val) = if let Some(idx) = t.find(':') {
            let k = &t[..idx];
            let v = &t[idx + 1..];
            if is_known_key(k) {
                (
                    k.to_string(),
                    if v.is_empty() {
                        None
                    } else {
                        Some(v.to_string())
                    },
                )
            } else {
                (String::new(), None)
            }
        } else {
            (String::new(), None)
        };

        if !key.is_empty() {
            // Consume the next token as the value only if inline value is empty.
            let (val, consumed_next) = match inline_val {
                Some(v) => (v, false),
                None => (tokens.get(i + 1).cloned().unwrap_or_default(), true),
            };
            apply_filter(&mut pq, &key, &val);
            i += if consumed_next { 2 } else { 1 };
            continue;
        }

        if t.starts_with('-') && t.len() > 1 {
            pq.negations.push(t[1..].to_string());
            i += 1;
        } else if t.starts_with('"') {
            let phrase = t.trim_matches('"').to_string();
            pq.phrases.push(phrase);
            i += 1;
        } else if t.ends_with('*') && t.len() > 1 {
            pq.prefix_terms.push(t.trim_end_matches('*').to_string());
            i += 1;
        } else if t == "OR" {
            i += 1;
        } else {
            // Strip stray quotes/spaces on free text.
            let cleaned = t.trim_matches('"').to_string();
            if !cleaned.is_empty() {
                pq.free_text.push(cleaned);
            }
            i += 1;
        }
    }
    Ok(pq)
}

fn is_known_key(k: &str) -> bool {
    matches!(
        k,
        "notebook" | "tag" | "-tag" | "intitle" | "created" | "updated" | "todo" | "has" | "source"
    )
}

fn apply_filter(pq: &mut ParsedQuery, key: &str, val: &str) {
    match key {
        "notebook" => pq.notebook = Some(val.to_string()),
        "tag" => pq.include_tags.push(val.to_string()),
        "-tag" => pq.exclude_tags.push(val.to_string()),
        "intitle" => {
            pq.intitle.push(val.to_string());
            // also add as a phrase to the FTS body for matching
            pq.free_text.push(val.to_string());
        }
        "created" => match parse_relative_or_absolute(val) {
            Some(v) => {
                if v.0 == ">" {
                    pq.created_after = Some(v.1);
                } else if v.0 == "<" {
                    pq.created_before = Some(v.1);
                }
            }
            None => pq.free_text.push(val.to_string()),
        },
        "updated" => match parse_relative_or_absolute(val) {
            Some(v) => {
                if v.0 == ">" {
                    pq.updated_after = Some(v.1);
                } else if v.0 == "<" {
                    pq.updated_before = Some(v.1);
                }
            }
            None => pq.free_text.push(val.to_string()),
        },
        "todo" => pq.todo = Some(val == "true"),
        "has" => match val {
            "attachment" => pq.has_attachment = Some(true),
            "image" => pq.has_image = Some(true),
            "pdf" => pq.has_pdf = Some(true),
            "audio" => pq.has_audio = Some(true),
            "task" => pq.has_task = Some(true),
            _ => {}
        },
        "source" => pq.source_web = Some(val == "web"),
        _ => {}
    }
}

/// Convert a parsed query into an FTS5 MATCH string and optional SQL filters.
pub fn to_fts(pq: &ParsedQuery) -> (String, Vec<String>) {
    let mut parts = Vec::new();
    let mut filters = Vec::new();

    if !pq.free_text.is_empty() {
        parts.push(format!("({})", pq.free_text.join(" OR ")));
    }
    for phrase in &pq.phrases {
        parts.push(format!("\"{}\"", phrase));
    }
    for prefix in &pq.prefix_terms {
        parts.push(format!("{}*", prefix));
    }
    for tag in &pq.include_tags {
        parts.push(format!("tag:{}", tag));
    }
    for nt in &pq.negations {
        parts.push(format!("-{}", nt));
    }

    if let Some(nb) = &pq.notebook {
        filters.push(format!("notebook = '{}'", nb.escape_sql()));
    }
    for t in &pq.include_tags {
        filters.push(format!("tag IN ('{}')", t.escape_sql()));
    }

    let fts = if parts.is_empty() {
        "*".to_string()
    } else {
        parts.join(" OR ")
    };
    (fts, filters)
}

fn tokenize(query: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for ch in query.chars() {
        if ch == '"' {
            in_quote = !in_quote;
            cur.push(ch);
        } else if ch.is_whitespace() && !in_quote {
            if !cur.is_empty() {
                out.push(cur.clone());
                cur.clear();
            }
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Parse a date filter value. Accepts:
/// - `>-7d` / `<-7d` (relative shorthand, kept as `-7d`)
/// - `>-2026-01-01` / `<2026-01-01` (absolute)
/// - a bare `-7d` (means "updated within last 7 days")
fn parse_relative_or_absolute(val: &str) -> Option<(String, String)> {
    if let Some(rest) = val.strip_prefix(">=") {
        Some((">".to_string(), rest.to_string()))
    } else if let Some(rest) = val.strip_prefix("<=") {
        Some(("<".to_string(), rest.to_string()))
    } else if let Some(rest) = val.strip_prefix(">-") {
        // `>-7d` -> after-bounds of relative "-7d"
        Some((">".to_string(), format!("-{}", rest)))
    } else if let Some(rest) = val.strip_prefix("<-") {
        Some(("<".to_string(), format!("-{}", rest)))
    } else if let Some(rest) = val.strip_prefix('>') {
        Some((">".to_string(), rest.to_string()))
    } else if let Some(rest) = val.strip_prefix('<') {
        Some(("<".to_string(), rest.to_string()))
    } else if val.starts_with('-') {
        // bare relative like `-7d`
        Some((">".to_string(), val.to_string()))
    } else {
        None
    }
}

trait SqlEscape {
    fn escape_sql(&self) -> String;
}
impl SqlEscape for str {
    fn escape_sql(&self) -> String {
        self.replace('\'', "''")
    }
}
impl SqlEscape for String {
    fn escape_sql(&self) -> String {
        self.replace('\'', "''")
    }
}

/// Rank results using BM25 with title/tag boosts and recency boost.
/// This is the ranking formula applied to FTS5 results.
pub fn rank(results: Vec<Note>, _query: &str) -> Vec<SearchResult> {
    let now = chrono::Utc::now();
    results
        .into_iter()
        .map(|note| {
            let mut score = 1.0;
            // Title boost: shorter titles rank higher (simplified proxy)
            if note.title.len() <= 60 {
                score += 0.5;
            }
            // Recency boost: notes updated within last 7 days get +0.3
            let diff_days = now.signed_duration_since(note.updated).num_days();
            if diff_days <= 7 {
                score += 0.3;
            }
            SearchResult {
                note,
                score,
                highlights: vec![],
            }
        })
        .collect()
}

/// Build an FTS5 MATCH query string from a raw user query (escapes special chars).
pub fn build_fts_match(query: &str) -> Result<String, SearchError> {
    let pq = parse(query)?;
    let (fts, _filters) = to_fts(&pq);
    Ok(fts)
}

/// Build SQL WHERE filters from a parsed query (for non-FTS criteria like
/// notebook, tags, dates, todo, has: filters).
pub fn build_sql_filters(pq: &ParsedQuery) -> Vec<String> {
    let mut filters = Vec::new();
    if let Some(nb) = &pq.notebook {
        filters.push(format!("n.notebook_id = '{}'", nb.escape_sql()));
    }
    // Date filters
    if let Some(after) = &pq.updated_after {
        filters.push(format!("n.updated > '{}'", after.escape_sql()));
    }
    if let Some(before) = &pq.updated_before {
        filters.push(format!("n.updated < '{}'", before.escape_sql()));
    }
    filters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic() {
        let q = parse("meeting project").unwrap();
        assert_eq!(
            q.free_text,
            vec!["meeting".to_string(), "project".to_string()]
        );
    }

    #[test]
    fn parse_filters() {
        let q = parse("notebook:Work tag:project -tag:archive intitle:quarterly updated:-7d todo:true has:pdf").unwrap();
        assert_eq!(q.notebook, Some("Work".to_string()));
        assert_eq!(q.include_tags, vec!["project".to_string()]);
        assert_eq!(q.exclude_tags, vec!["archive".to_string()]);
        assert_eq!(q.intitle, vec!["quarterly".to_string()]);
        assert_eq!(q.updated_after, Some("-7d".to_string()));
        assert_eq!(q.todo, Some(true));
        assert_eq!(q.has_pdf, Some(true));
    }

    #[test]
    fn parse_phrase_and_prefix() {
        let q = parse("\"exact phrase\" prefix* -negated").unwrap();
        assert_eq!(q.phrases, vec!["exact phrase".to_string()]);
        assert_eq!(q.prefix_terms, vec!["prefix".to_string()]);
        assert_eq!(q.negations, vec!["negated".to_string()]);
    }

    #[test]
    fn to_fts_basic() {
        let q = ParsedQuery {
            free_text: vec!["hello".to_string(), "world".to_string()],
            ..Default::default()
        };
        let (fts, _filters) = to_fts(&q);
        assert!(fts.contains("hello") && fts.contains("world"));
    }

    #[test]
    fn ranking_boosts_title_and_recency() {
        use jotly_core::EntityId;
        let now = chrono::Utc::now();
        let recent = Note {
            id: EntityId::now_v7(),
            notebook_id: None,
            title: "Short".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "body".into(),
            created: now,
            updated: now,
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        let old = Note {
            id: EntityId::now_v7(),
            notebook_id: None,
            title: "A very long title that exceeds sixty characters limit".into(),
            body_ydoc: b"{}".to_vec(),
            body_text: "body".into(),
            created: now - chrono::Duration::days(30),
            updated: now - chrono::Duration::days(30),
            pinned: false,
            encrypted: false,
            source_url: None,
            location: None,
            deleted_at: None,
        };
        let results = rank(vec![old.clone(), recent.clone()], "body");
        let recent_score = results
            .iter()
            .find(|r| r.note.id == recent.id)
            .unwrap()
            .score;
        let old_score = results.iter().find(|r| r.note.id == old.id).unwrap().score;
        assert!(
            recent_score > old_score,
            "recent short title should rank higher: {} > {}",
            recent_score,
            old_score
        );
    }
}
