//! Loopback web-clipper channel.
//!
//! The browser extension talks to the desktop app over `127.0.0.1:<port>`.
//! Every request must carry a per-install `X-Jotly-Token` and an extension
//! `Origin`; anything else is rejected before any note is created.
//!
//! The port and token are saved in `clipper.json` in the app data folder, so a
//! paired extension keeps working after Jotly restarts. The pairing code shown
//! in Settings is the first 8 characters of the token.
//!
//! The same channel also serves local apps on this computer, such as the
//! Claude Desktop connector (`Jotly --mcp`, see `mcp.rs`): `GET /notebooks`
//! and `POST /notes`. Those need the token too, and refuse web pages (a
//! browser always sends an `Origin` header; local apps send none).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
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

use jotly_core::{Attachment, EntityId, Note, Notebook, OcrStatus, Tag};
use jotly_store::{open, AttachmentRepo, BlobStore, NoteRepo, NoteTagRepo, NotebookRepo, TagRepo};

/// Called after a note is saved through this channel (refreshes the window).
pub type OnChange = Arc<dyn Fn() + Send + Sync>;

/// Shared clipper state.
#[derive(Clone)]
pub struct ClipState {
    pub token: Arc<String>,
    pub db_path: PathBuf,
    pub blob_root: PathBuf,
    /// Wrong pairing codes since start; pairing stops after `MAX_PAIR_FAILURES`.
    pub pair_failures: Arc<AtomicU32>,
    /// Run after a note is saved, so the open window shows it straight away.
    pub on_change: Option<OnChange>,
}

/// Port tried first on a new install, so most people see the same number.
pub const DEFAULT_PORT: u16 = 48613;
/// Wrong pairing codes allowed before pairing is refused until Jotly restarts.
pub const MAX_PAIR_FAILURES: u32 = 20;
/// Largest note body accepted from Claude (`POST /notes`).
pub const NOTE_BODY_LIMIT: usize = 64 * 1024 * 1024;
const CONFIG_FILE: &str = "clipper.json";

/// What is saved between launches.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClipperConfig {
    pub port: u16,
    pub token: String,
}

/// A new random token: 32 hex characters (128 bits) from the OS generator.
pub fn new_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 16];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Read the saved port and token, or make new ones on first run.
pub fn load_config(data_dir: &Path) -> ClipperConfig {
    std::fs::read(data_dir.join(CONFIG_FILE))
        .ok()
        .and_then(|b| serde_json::from_slice::<ClipperConfig>(&b).ok())
        .filter(|c| c.token.len() >= 16 && c.token.chars().all(|ch| ch.is_ascii_hexdigit()))
        .unwrap_or_else(|| ClipperConfig {
            port: DEFAULT_PORT,
            token: new_token(),
        })
}

/// Save the port and token for the next launch.
pub fn save_config(data_dir: &Path, cfg: &ClipperConfig) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(data_dir.join(CONFIG_FILE), json).map_err(|e| e.to_string())
}

/// The pairing code for a token: its first 8 characters.
pub fn pairing_code(token: &str) -> String {
    token.get(..8).unwrap_or(token).to_string()
}

/// A running clipper server handle.
pub struct ClipperServer {
    pub addr: SocketAddr,
    #[allow(dead_code)]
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
#[allow(dead_code)] // full request shape from the web clipper; not every field is used yet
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
            a.iter()
                .zip(b.iter())
                .fold(0u8, |acc, (x, y)| acc | (x ^ y))
                == 0
        }
        None => false,
    }
}

fn unauthorized(msg: &str) -> axum::response::Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({ "error": msg })),
    )
        .into_response()
}

fn forbidden(msg: &str) -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": msg })),
    )
        .into_response()
}

/// Build the clipper router. Public for tests.
pub fn router(state: ClipState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/pair", post(pair))
        .route("/clip", post(clip))
        .route("/notebooks", get(notebooks))
        // Notes from Claude can be whole long chats: allow far more than
        // axum's 2 MB default.
        .route(
            "/notes",
            post(create_note).layer(axum::extract::DefaultBodyLimit::max(NOTE_BODY_LIMIT)),
        )
        .with_state(state)
}

async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        ok: true,
        service: "jotly-clipper",
    })
}

async fn pair(
    State(state): State<ClipState>,
    headers: HeaderMap,
    Json(req): Json<PairRequest>,
) -> impl IntoResponse {
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if !origin_allowed(origin) {
        return (
            StatusCode::FORBIDDEN,
            Json(PairResponse {
                ok: false,
                token: None,
            }),
        );
    }
    if state.pair_failures.load(Ordering::Relaxed) >= MAX_PAIR_FAILURES {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(PairResponse {
                ok: false,
                token: None,
            }),
        );
    }
    // The pairing code is the token prefix, shown in Settings → Web clipper.
    let expected = pairing_code(&state.token);
    if expected.len() == 8 && req.code.trim().eq_ignore_ascii_case(&expected) {
        (
            StatusCode::OK,
            Json(PairResponse {
                ok: true,
                token: Some((*state.token).clone()),
            }),
        )
    } else {
        state.pair_failures.fetch_add(1, Ordering::Relaxed);
        (
            StatusCode::UNAUTHORIZED,
            Json(PairResponse {
                ok: false,
                token: None,
            }),
        )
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
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "empty clip" })),
        )
            .into_response();
    }

    match persist_clip(&state, &req) {
        Ok((note_id, attachments)) => {
            notify(&state);
            (
                StatusCode::OK,
                Json(ClipResponse {
                    ok: true,
                    note_id: note_id.to_string(),
                    attachments,
                }),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": e })),
        )
            .into_response(),
    }
}

fn notify(state: &ClipState) {
    crate::folder_sync::kick();
    if let Some(f) = &state.on_change {
        f();
    }
}

/// Local apps send no `Origin`; browser extensions send their own. Web pages
/// always send theirs, so they are refused.
pub fn local_origin_allowed(origin: Option<&str>) -> bool {
    origin.is_none() || origin_allowed(origin)
}

/// Check origin and token for the local-app routes.
fn local_auth(state: &ClipState, headers: &HeaderMap) -> Result<(), axum::response::Response> {
    let origin = headers.get("origin").and_then(|v| v.to_str().ok());
    if !local_origin_allowed(origin) {
        return Err(forbidden("origin not allowed"));
    }
    if !token_ok(headers, &state.token) {
        return Err(unauthorized("invalid or missing token"));
    }
    Ok(())
}

fn error(status: StatusCode, msg: impl Into<String>) -> axum::response::Response {
    (status, Json(serde_json::json!({ "error": msg.into() }))).into_response()
}

#[derive(Debug, Serialize)]
pub struct NotebookInfo {
    pub id: String,
    pub name: String,
    pub stack: Option<String>,
}

fn live_notebooks(conn: &rusqlite::Connection) -> Result<Vec<Notebook>, String> {
    Ok(NotebookRepo::new(conn)
        .list()
        .map_err(|e| e.to_string())?
        .into_iter()
        .filter(|n| n.deleted_at.is_none())
        .collect())
}

async fn notebooks(State(state): State<ClipState>, headers: HeaderMap) -> axum::response::Response {
    if let Err(r) = local_auth(&state, &headers) {
        return r;
    }
    let result = open(&state.db_path)
        .map_err(|e| e.to_string())
        .and_then(|conn| live_notebooks(&conn));
    match result {
        Ok(list) => Json(serde_json::json!({
            "notebooks": list
                .into_iter()
                .map(|n| NotebookInfo {
                    id: n.id.to_string(),
                    name: n.name,
                    stack: n.stack,
                })
                .collect::<Vec<_>>()
        }))
        .into_response(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// A note sent by a local app (for example Claude).
#[derive(Debug, Deserialize)]
pub struct NoteRequest {
    pub title: String,
    /// Markdown; stored as the note's rich text.
    pub content: String,
    /// Notebook name or id. Empty or missing: no notebook.
    pub notebook: Option<String>,
    /// Make the notebook when no notebook has that name.
    #[serde(default)]
    pub create_notebook: bool,
    /// Tag names; missing tags are made.
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct NoteResponse {
    pub ok: bool,
    pub note_id: String,
    pub notebook: Option<String>,
}

async fn create_note(
    State(state): State<ClipState>,
    headers: HeaderMap,
    Json(req): Json<NoteRequest>,
) -> axum::response::Response {
    if let Err(r) = local_auth(&state, &headers) {
        return r;
    }
    if req.title.trim().is_empty() && req.content.trim().is_empty() {
        return error(
            StatusCode::BAD_REQUEST,
            "The note has no title and no content.",
        );
    }
    match persist_note(&state, &req) {
        Ok(Ok(resp)) => {
            notify(&state);
            Json(resp).into_response()
        }
        Ok(Err(not_found)) => error(StatusCode::NOT_FOUND, not_found),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

/// Markdown to the sanitized HTML the editor stores.
pub fn markdown_to_html(md: &str) -> String {
    use pulldown_cmark::{html, Options, Parser};
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut out = String::new();
    html::push_html(&mut out, Parser::new_ext(md, opts));
    jotly_core::sanitize::sanitize(&out)
}

/// Outer error: storage failed. Inner error: the notebook was not found.
fn persist_note(
    state: &ClipState,
    req: &NoteRequest,
) -> Result<Result<NoteResponse, String>, String> {
    let conn = open(&state.db_path).map_err(|e| e.to_string())?;
    let now = chrono::Utc::now();

    let mut notebook: Option<Notebook> = None;
    if let Some(wanted) = req
        .notebook
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let list = live_notebooks(&conn)?;
        let found = list
            .iter()
            .find(|n| n.id.to_string().eq_ignore_ascii_case(wanted))
            .or_else(|| {
                list.iter()
                    .find(|n| n.name.trim().eq_ignore_ascii_case(wanted))
            })
            .cloned();
        notebook = match found {
            Some(n) => Some(n),
            None if req.create_notebook => {
                let nb = Notebook {
                    id: EntityId::now_v7(),
                    name: wanted.to_string(),
                    stack: None,
                    parent_id: None,
                    color: None,
                    created: now,
                    updated: now,
                    deleted_at: None,
                };
                NotebookRepo::new(&conn)
                    .insert(&nb)
                    .map_err(|e| e.to_string())?;
                Some(nb)
            }
            None => {
                let names: Vec<_> = list.iter().map(|n| format!("\"{}\"", n.name)).collect();
                return Ok(Err(if names.is_empty() {
                    format!(
                        "There is no notebook named \"{wanted}\", and Jotly has no notebooks yet."
                    )
                } else {
                    format!(
                        "There is no notebook named \"{wanted}\". The notebooks are: {}.",
                        names.join(", ")
                    )
                }));
            }
        };
    }

    let html = markdown_to_html(&req.content);
    let text = crate::commands::html_to_text(&html);
    let note_id = EntityId::now_v7();
    let note = Note {
        id: note_id,
        notebook_id: notebook.as_ref().map(|n| n.id),
        title: if req.title.trim().is_empty() {
            "Untitled".to_string()
        } else {
            req.title.trim().to_string()
        },
        body_ydoc: html.into_bytes(),
        body_text: text,
        created: now,
        updated: now,
        pinned: false,
        encrypted: false,
        source_url: None,
        location: None,
        deleted_at: None,
    };
    NoteRepo::new(&conn)
        .insert(&note)
        .map_err(|e| e.to_string())?;

    let wanted_tags: Vec<String> = req
        .tags
        .iter()
        .flatten()
        .map(|t| t.trim().trim_start_matches('#').trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if !wanted_tags.is_empty() {
        let tag_repo = TagRepo::new(&conn);
        let mut existing = tag_repo.list().map_err(|e| e.to_string())?;
        let mut ids = Vec::new();
        for name in wanted_tags {
            let id = match existing.iter().find(|t| t.name.eq_ignore_ascii_case(&name)) {
                Some(t) => t.id,
                None => {
                    let tag = Tag {
                        id: EntityId::now_v7(),
                        name,
                        parent_id: None,
                        color: None,
                        created: now,
                        updated: now,
                        deleted_at: None,
                    };
                    tag_repo.insert(&tag).map_err(|e| e.to_string())?;
                    let id = tag.id;
                    existing.push(tag);
                    id
                }
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        NoteTagRepo::new(&conn)
            .set_for_note(note_id, &ids)
            .map_err(|e| e.to_string())?;
    }

    Ok(Ok(NoteResponse {
        ok: true,
        note_id: note_id.to_string(),
        notebook: notebook.map(|n| n.name),
    }))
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
        notebook_id: req
            .notebook_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok()),
        title: if req.title.trim().is_empty() {
            "Clipped page".to_string()
        } else {
            req.title.clone()
        },
        body_ydoc: body.as_bytes().to_vec(),
        body_text: body,
        created: now,
        updated: now,
        pinned: false,
        encrypted: false,
        source_url: Some(req.url.clone()),
        location: Some(format!(
            "clipped:{}",
            req.clipped_at.clone().unwrap_or_else(|| now.to_rfc3339())
        )),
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
            ocr_status: if img.mime.starts_with("image/") {
                OcrStatus::Pending
            } else {
                OcrStatus::Skipped
            },
            created: now,
        };
        if att_repo.insert(&att).is_ok() {
            stored += 1;
        }
    }
    Ok((note_id, stored))
}

/// Bind 127.0.0.1 on the preferred port, or on any free port if it is taken.
pub fn bind_loopback(preferred: u16) -> Result<std::net::TcpListener, String> {
    if preferred != 0 {
        if let Ok(l) = std::net::TcpListener::bind(("127.0.0.1", preferred)) {
            return Ok(l);
        }
        tracing::warn!("web clipper port {preferred} is in use; picking another");
    }
    std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())
}

/// Start the loopback clipper server on the saved port (or a free one).
pub fn start(
    db_path: PathBuf,
    blob_root: PathBuf,
    token: String,
    preferred_port: u16,
    on_change: Option<OnChange>,
) -> Result<ClipperServer, String> {
    let state = ClipState {
        token: Arc::new(token.clone()),
        db_path,
        blob_root,
        pair_failures: Arc::new(AtomicU32::new(0)),
        on_change,
    };
    let app = router(state);

    // Bind synchronously so the caller learns the port immediately.
    let std_listener = bind_loopback(preferred_port)?;
    std_listener
        .set_nonblocking(true)
        .map_err(|e| e.to_string())?;
    let addr = std_listener.local_addr().map_err(|e| e.to_string())?;

    std::thread::Builder::new()
        .name("jotly-clipper".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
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
            pair_failures: Arc::new(AtomicU32::new(0)),
            on_change: None,
        }
    }

    async fn call(
        app: &Router,
        method: Method,
        uri: &str,
        origin: Option<&str>,
        token: Option<&str>,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let mut b = Request::builder()
            .method(method)
            .uri(uri)
            .header("content-type", "application/json");
        if let Some(o) = origin {
            b = b.header("origin", o);
        }
        if let Some(t) = token {
            b = b.header("x-jotly-token", t);
        }
        let resp = app
            .clone()
            .oneshot(b.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null),
        )
    }

    #[tokio::test]
    async fn rejects_missing_and_invalid_token() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let clip = serde_json::json!({ "mode": "article", "title": "T", "url": "https://e/x", "text": "body" });

        let (status, _) = call(
            &app,
            Method::POST,
            "/clip",
            Some("chrome-extension://abc"),
            None,
            clip.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);

        let (status, _) = call(
            &app,
            Method::POST,
            "/clip",
            Some("chrome-extension://abc"),
            Some("wrong"),
            clip.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn rejects_disallowed_origins() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let clip = serde_json::json!({ "mode": "article", "title": "T", "url": "https://e/x", "text": "body" });

        // No origin.
        let (status, _) = call(
            &app,
            Method::POST,
            "/clip",
            None,
            Some("testtoken123456"),
            clip.clone(),
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);

        // Web page origin, not an extension.
        let (status, _) = call(
            &app,
            Method::POST,
            "/clip",
            Some("https://evil.example"),
            Some("testtoken123456"),
            clip.clone(),
        )
        .await;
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

        let (status, body) = call(
            &app,
            Method::POST,
            "/clip",
            Some("chrome-extension://abc"),
            Some("testtoken123456"),
            clip,
        )
        .await;
        assert_eq!(status, StatusCode::OK, "clip failed: {body:?}");
        assert_eq!(body["ok"], true);
        assert_eq!(body["attachments"], 1);

        // The note exists with source_url and clipped date.
        let conn = open(dir.path().join("jotly.db")).unwrap();
        let notes = NoteRepo::new(&conn).list().unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].title, "Clipped article");
        assert_eq!(
            notes[0].source_url.as_deref(),
            Some("https://example.com/post")
        );
        assert!(notes[0]
            .location
            .as_deref()
            .unwrap()
            .starts_with("clipped:"));
        assert!(notes[0].body_text.contains("saved for later"));

        let atts = AttachmentRepo::new(&conn)
            .list_for_note(notes[0].id)
            .unwrap();
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0].filename, "hero.png");
        assert_eq!(atts[0].mime, "image/png");
    }

    #[tokio::test]
    async fn pair_requires_correct_code() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let ext = Some("chrome-extension://abc");
        let (status, body) = call(
            &app,
            Method::POST,
            "/pair",
            ext,
            None,
            serde_json::json!({ "code": "testtoke" }),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["ok"], true);
        assert_eq!(body["token"], "testtoken123456");

        let (status, _) = call(
            &app,
            Method::POST,
            "/pair",
            ext,
            None,
            serde_json::json!({ "code": "nope" }),
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn pair_rejects_web_pages() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let code = serde_json::json!({ "code": "testtoke" });
        let (status, _) = call(&app, Method::POST, "/pair", None, None, code.clone()).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = call(
            &app,
            Method::POST,
            "/pair",
            Some("https://evil.example"),
            None,
            code,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn pair_locks_after_too_many_wrong_codes() {
        let dir = tempfile::tempdir().unwrap();
        let app = router(test_state(dir.path()));
        let ext = Some("chrome-extension://abc");
        for _ in 0..MAX_PAIR_FAILURES {
            let (status, _) = call(
                &app,
                Method::POST,
                "/pair",
                ext,
                None,
                serde_json::json!({ "code": "deadbeef" }),
            )
            .await;
            assert_eq!(status, StatusCode::UNAUTHORIZED);
        }
        // Even the right code is refused now, until Jotly restarts.
        let (status, _) = call(
            &app,
            Method::POST,
            "/pair",
            ext,
            None,
            serde_json::json!({ "code": "testtoke" }),
        )
        .await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    }

    #[test]
    fn config_survives_restart() {
        let dir = tempfile::tempdir().unwrap();
        let first = load_config(dir.path());
        assert_eq!(first.port, DEFAULT_PORT);
        assert_eq!(first.token.len(), 32);
        save_config(dir.path(), &first).unwrap();
        assert_eq!(load_config(dir.path()), first);
        assert_ne!(new_token(), new_token());
    }

    #[test]
    fn corrupt_config_gets_a_new_token() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(CONFIG_FILE), b"{not json").unwrap();
        let cfg = load_config(dir.path());
        assert_eq!(cfg.token.len(), 32);
        assert_eq!(pairing_code(&cfg.token).len(), 8);
    }

    #[test]
    fn falls_back_when_port_is_taken() {
        let held = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let busy = held.local_addr().unwrap().port();
        let l = bind_loopback(busy).unwrap();
        assert_ne!(l.local_addr().unwrap().port(), busy);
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
