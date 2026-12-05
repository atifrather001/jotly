//! Jotly sync server: axum routes over a pluggable [`ServerStore`].
//!
//! Accounts (Argon2id), devices, CRDT body push/pull, opaque E2EE notes,
//! resumable chunked attachment uploads, and selective-sync preferences.

pub mod store;

use std::sync::Arc;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use jotly_sync::NoteDoc;

pub use store::{AttachmentChunk, MemoryStore, ServerStore, StoreError, User};

/// Shared server state.
#[derive(Clone)]
pub struct AppState {
    pub store: Arc<dyn ServerStore>,
}

impl AppState {
    pub fn memory() -> Self {
        Self {
            store: Arc::new(MemoryStore::new()),
        }
    }
    pub fn with_store(store: Arc<dyn ServerStore>) -> Self {
        Self { store }
    }
}

/// Build the sync server router.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/auth/register", post(register))
        .route("/auth/login", post(login))
        .route("/devices", get(list_devices).post(add_device))
        .route("/devices/{id}", axum::routing::delete(remove_device))
        .route("/sync/{note_id}/push", post(push_body))
        .route("/sync/{note_id}/pull", post(pull_body))
        .route("/sync/{note_id}/state-vector", get(state_vector))
        .route("/e2ee/{note_id}", post(put_e2ee).get(get_e2ee))
        .route("/attachments/chunk", post(put_chunk))
        .route("/attachments/{hash}", get(get_attachment))
        .route("/selective", get(get_selective).post(set_selective))
        // sharing
        .route("/shares", post(create_share))
        .route("/shares/grant", post(grant_access))
        .route("/shares/shared-with-me", get(shared_with_me))
        .route("/shares/{token}", get(public_share).delete(revoke_share))
        // comments
        .route(
            "/notes/{note_id}/comments",
            get(list_comments).post(add_comment),
        )
        .route("/comments/{id}/resolve", post(resolve_comment))
        // presence
        .route(
            "/collab/{note_id}/awareness",
            get(get_awareness).post(set_awareness),
        )
        // web clipper fallback
        .route("/clip", post(store_clip))
        .with_state(state)
}

// ── Health ────────────────────────────────────────────────────────────────

#[derive(Serialize)]
struct Health {
    ok: bool,
    service: &'static str,
    version: &'static str,
}

async fn health() -> Json<Health> {
    Json(Health {
        ok: true,
        service: "jotly-server",
        version: env!("CARGO_PKG_VERSION"),
    })
}

// ── Errors ────────────────────────────────────────────────────────────────

struct ApiError(StoreError);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        let code = match self.0 {
            StoreError::NotFound => StatusCode::NOT_FOUND,
            StoreError::Conflict(_) => StatusCode::CONFLICT,
            StoreError::Unauthorized => StatusCode::UNAUTHORIZED,
            StoreError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            code,
            Json(serde_json::json!({ "error": self.0.to_string() })),
        )
            .into_response()
    }
}

impl From<StoreError> for ApiError {
    fn from(e: StoreError) -> Self {
        ApiError(e)
    }
}

// ── Auth ──────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct RegisterRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct UserResponse {
    id: String,
    email: String,
    created: String,
}

/// Hash a password with Argon2id and return the PHC string.
pub fn hash_password(password: &str) -> Result<String, String> {
    use argon2::password_hash::SaltString;
    use argon2::{Argon2, PasswordHasher};
    use rand::RngCore;

    let mut salt_bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut salt_bytes);
    let salt = SaltString::encode_b64(&salt_bytes).map_err(|e| e.to_string())?;
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| e.to_string())
}

/// Verify a password against a PHC string.
pub fn verify_password(password: &str, phc: &str) -> bool {
    use argon2::password_hash::{PasswordHash, PasswordVerifier};
    use argon2::Argon2;
    match PasswordHash::new(phc) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

async fn register(
    State(state): State<AppState>,
    Json(req): Json<RegisterRequest>,
) -> Result<Json<UserResponse>, ApiError> {
    if !req.email.contains('@') {
        return Err(ApiError(StoreError::Conflict("invalid email".into())));
    }
    if req.password.len() < 8 {
        return Err(ApiError(StoreError::Conflict("password too short".into())));
    }
    let phc = hash_password(&req.password).map_err(StoreError::Storage)?;
    let user = state.store.create_user(&req.email, &phc)?;
    Ok(Json(UserResponse {
        id: user.id.to_string(),
        email: user.email,
        created: user.created.to_rfc3339(),
    }))
}

#[derive(Deserialize)]
struct LoginRequest {
    email: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    ok: bool,
    user_id: String,
    token: String,
}

async fn login(
    State(state): State<AppState>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, ApiError> {
    let user = state.store.find_user(&req.email)?;
    if !verify_password(&req.password, &user.password_hash) {
        return Err(ApiError(StoreError::Unauthorized));
    }
    // A real deployment issues a signed JWT; the self-hosted single-user mode
    // uses an opaque per-session token.
    let token = Uuid::now_v7().to_string();
    Ok(Json(LoginResponse {
        ok: true,
        user_id: user.id.to_string(),
        token,
    }))
}

// ── Devices ───────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct DeviceRequest {
    user_id: String,
    name: String,
}

#[derive(Serialize)]
struct DeviceResponse {
    id: String,
    user_id: String,
    name: String,
    created: String,
}

impl From<store::Device> for DeviceResponse {
    fn from(d: store::Device) -> Self {
        Self {
            id: d.id.to_string(),
            user_id: d.user_id.to_string(),
            name: d.name,
            created: d.created.to_rfc3339(),
        }
    }
}

async fn add_device(
    State(state): State<AppState>,
    Json(req): Json<DeviceRequest>,
) -> Result<Json<DeviceResponse>, ApiError> {
    let user_id = Uuid::parse_str(&req.user_id).map_err(|_| ApiError(StoreError::NotFound))?;
    Ok(Json(state.store.add_device(user_id, &req.name)?.into()))
}

#[derive(Deserialize)]
struct ListDevicesQuery {
    user_id: String,
}

async fn list_devices(
    State(state): State<AppState>,
    axum::extract::Query(q): axum::extract::Query<ListDevicesQuery>,
) -> Result<Json<Vec<DeviceResponse>>, ApiError> {
    let user_id = Uuid::parse_str(&q.user_id).map_err(|_| ApiError(StoreError::NotFound))?;
    Ok(Json(
        state
            .store
            .list_devices(user_id)?
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

async fn remove_device(
    State(state): State<AppState>,
    Path(id): Path<String>,
    axum::extract::Query(q): axum::extract::Query<ListDevicesQuery>,
) -> Result<StatusCode, ApiError> {
    let device_id = Uuid::parse_str(&id).map_err(|_| ApiError(StoreError::NotFound))?;
    let user_id = Uuid::parse_str(&q.user_id).map_err(|_| ApiError(StoreError::NotFound))?;
    state.store.remove_device(user_id, device_id)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Sync (CRDT bodies) ────────────────────────────────────────────────────

#[derive(Deserialize)]
struct PushBodyRequest {
    device_id: String,
    /// Base64-encoded Yjs update.
    update: String,
}

async fn push_body(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
    Json(req): Json<PushBodyRequest>,
) -> Result<StatusCode, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let device = Uuid::parse_str(&req.device_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let bytes = base64_decode(&req.update).map_err(|e| ApiError(StoreError::Storage(e)))?;
    state.store.push_body_update(note, device, &bytes)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PullBodyRequest {
    /// Base64-encoded state vector the client already has.
    since: String,
}

#[derive(Serialize)]
struct PullBodyResponse {
    /// Base64-encoded Yjs update delta.
    update: String,
}

async fn pull_body(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
    Json(req): Json<PullBodyRequest>,
) -> Result<Json<PullBodyResponse>, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let since = base64_decode(&req.since).map_err(|e| ApiError(StoreError::Storage(e)))?;
    let update = state.store.pull_body_update(note, &since)?;
    Ok(Json(PullBodyResponse {
        update: base64_encode(&update),
    }))
}

#[derive(Serialize)]
struct StateVectorResponse {
    state_vector: String,
}

async fn state_vector(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
) -> Result<Json<StateVectorResponse>, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let sv = state.store.body_state_vector(note)?;
    Ok(Json(StateVectorResponse {
        state_vector: base64_encode(&sv),
    }))
}

// ── E2EE notes ────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct E2eeRequest {
    ciphertext: String,
}

async fn put_e2ee(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
    Json(req): Json<E2eeRequest>,
) -> Result<StatusCode, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let bytes = base64_decode(&req.ciphertext).map_err(|e| ApiError(StoreError::Storage(e)))?;
    state.store.put_e2ee_note(note, &bytes)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct E2eeResponse {
    ciphertext: String,
}

async fn get_e2ee(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
) -> Result<Json<E2eeResponse>, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let bytes = state.store.get_e2ee_note(note)?;
    Ok(Json(E2eeResponse {
        ciphertext: base64_encode(&bytes),
    }))
}

// ── Attachments (resumable chunks) ────────────────────────────────────────

#[derive(Deserialize)]
struct ChunkRequest {
    hash: String,
    index: u32,
    total: u32,
    data: String,
}

async fn put_chunk(
    State(state): State<AppState>,
    Json(req): Json<ChunkRequest>,
) -> Result<StatusCode, ApiError> {
    let bytes = base64_decode(&req.data).map_err(|e| ApiError(StoreError::Storage(e)))?;
    state.store.put_attachment_chunk(AttachmentChunk {
        hash: req.hash,
        index: req.index,
        total: req.total,
        bytes,
    })?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct AttachmentResponse {
    data: String,
    complete: bool,
}

async fn get_attachment(
    State(state): State<AppState>,
    Path(hash): Path<String>,
) -> Result<Json<AttachmentResponse>, ApiError> {
    let complete = state.store.attachment_complete(&hash)?;
    let data = if complete {
        state.store.attachment(&hash)?
    } else {
        Vec::new()
    };
    Ok(Json(AttachmentResponse {
        data: base64_encode(&data),
        complete,
    }))
}

// ── Selective sync ────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct SelectiveRequest {
    user_id: String,
    notebook_id: String,
    offline: bool,
}

async fn set_selective(
    State(state): State<AppState>,
    Json(req): Json<SelectiveRequest>,
) -> Result<StatusCode, ApiError> {
    let user = Uuid::parse_str(&req.user_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let nb = Uuid::parse_str(&req.notebook_id).map_err(|_| ApiError(StoreError::NotFound))?;
    state.store.set_selective(user, nb, req.offline)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_selective(
    State(state): State<AppState>,
    axum::extract::Query(q): axum::extract::Query<ListDevicesQuery>,
) -> Result<Json<Vec<(String, bool)>>, ApiError> {
    let user = Uuid::parse_str(&q.user_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let list = state.store.selective(user)?;
    Ok(Json(
        list.into_iter()
            .map(|(id, off)| (id.to_string(), off))
            .collect(),
    ))
}

// ── Web clipper fallback ──────────────────────────────────────────────────

#[derive(Deserialize)]
struct ClipPayload {
    mode: String,
    title: String,
    url: String,
    text: String,
    comment: Option<String>,
    clipped_at: Option<String>,
}

#[derive(Serialize)]
struct ClipStored {
    ok: bool,
    note_id: String,
}

async fn store_clip(
    State(state): State<AppState>,
    Json(req): Json<ClipPayload>,
) -> Result<Json<ClipStored>, ApiError> {
    let note_id = Uuid::now_v7();
    let mut text = req.text;
    if let Some(c) = &req.comment {
        if !c.trim().is_empty() {
            text.push_str("\n\n---\n");
            text.push_str(c);
        }
    }
    // Store the body as a Yjs document so it streams to clients.
    let mut doc = NoteDoc::new();
    doc.append(&text);
    state
        .store
        .push_body_update(note_id, Uuid::now_v7(), &doc.encode_full_update().unwrap())?;
    state.store.store_clip(store::ClipRecord {
        note_id,
        title: req.title,
        url: req.url,
        text,
        clipped_at: req
            .clipped_at
            .unwrap_or_else(|| chrono::Utc::now().to_rfc3339()),
    })?;
    let _ = req.mode;
    Ok(Json(ClipStored {
        ok: true,
        note_id: note_id.to_string(),
    }))
}

// ── base64 helpers ────────────────────────────────────────────────────────

fn base64_encode(bytes: &[u8]) -> String {
    use base64::{engine::general_purpose::STANDARD, Engine};
    STANDARD.encode(bytes)
}

fn base64_decode(s: &str) -> Result<Vec<u8>, String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    STANDARD.decode(s).map_err(|e| e.to_string())
}

// ── Sharing ───────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct CreateShareRequest {
    /// "note" or "notebook".
    target_type: String,
    target_id: String,
    password: Option<String>,
    expires_in_secs: Option<i64>,
}

#[derive(Serialize)]
struct ShareResponse {
    id: String,
    token: String,
    target_type: String,
    target_id: String,
    expires_at: Option<String>,
    password_protected: bool,
}

fn target_from(s: &str) -> jotly_core::ShareTarget {
    if s == "notebook" {
        jotly_core::ShareTarget::Notebook
    } else {
        jotly_core::ShareTarget::Note
    }
}

async fn create_share(
    State(state): State<AppState>,
    Json(req): Json<CreateShareRequest>,
) -> Result<Json<ShareResponse>, ApiError> {
    let target = Uuid::parse_str(&req.target_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let password_hash = match req.password {
        Some(p) if !p.is_empty() => Some(hash_password(&p).map_err(StoreError::Storage)?),
        _ => None,
    };
    let expires_at = req
        .expires_in_secs
        .map(|s| chrono::Utc::now() + chrono::Duration::seconds(s));
    let share = jotly_core::Share {
        id: Uuid::now_v7(),
        target_type: target_from(&req.target_type),
        target_id: target,
        token: Uuid::now_v7().to_string().replace('-', ""),
        password_hash,
        expires_at,
        revoked: false,
        created: chrono::Utc::now(),
    };
    let created = state.store.create_share(share)?;
    Ok(Json(ShareResponse {
        id: created.id.to_string(),
        token: created.token,
        target_type: req.target_type,
        target_id: target.to_string(),
        expires_at: created.expires_at.map(|d| d.to_rfc3339()),
        password_protected: created.password_hash.is_some(),
    }))
}

#[derive(Deserialize)]
struct PublicShareQuery {
    password: Option<String>,
}

#[derive(Serialize)]
struct PublicShareResponse {
    target_id: String,
    text: String,
    read_only: bool,
}

/// Public read-only access. Revocation and expiry are checked on every request.
async fn public_share(
    State(state): State<AppState>,
    Path(token): Path<String>,
    axum::extract::Query(q): axum::extract::Query<PublicShareQuery>,
) -> Result<Json<PublicShareResponse>, ApiError> {
    let share = state.store.share_by_token(&token)?;
    if share.revoked {
        return Err(ApiError(StoreError::NotFound));
    }
    if let Some(exp) = share.expires_at {
        if exp <= chrono::Utc::now() {
            return Err(ApiError(StoreError::NotFound));
        }
    }
    if let Some(phc) = &share.password_hash {
        let provided = q.password.unwrap_or_default();
        if !verify_password(&provided, phc) {
            return Err(ApiError(StoreError::Unauthorized));
        }
    }
    let text = state.store.note_text(share.target_id)?;
    Ok(Json(PublicShareResponse {
        target_id: share.target_id.to_string(),
        text,
        read_only: true,
    }))
}

async fn revoke_share(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let share_id = Uuid::parse_str(&id).map_err(|_| ApiError(StoreError::NotFound))?;
    state.store.revoke_share(share_id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct GrantRequest {
    target_type: String,
    target_id: String,
    grantee_id: Option<String>,
    grantee_email: Option<String>,
    role: String,
}

async fn grant_access(
    State(state): State<AppState>,
    Json(req): Json<GrantRequest>,
) -> Result<StatusCode, ApiError> {
    let target = Uuid::parse_str(&req.target_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let grant = jotly_core::ShareGrant {
        id: Uuid::now_v7(),
        target_type: target_from(&req.target_type),
        target_id: target,
        grantee_id: req
            .grantee_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok()),
        grantee_email: req.grantee_email,
        role: jotly_core::ShareRole::parse(&req.role),
        created: chrono::Utc::now(),
        revoked: false,
    };
    state.store.grant(grant)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize)]
struct GrantResponse {
    id: String,
    target_type: String,
    target_id: String,
    role: String,
    created: String,
}

async fn shared_with_me(
    State(state): State<AppState>,
    axum::extract::Query(q): axum::extract::Query<ListDevicesQuery>,
) -> Result<Json<Vec<GrantResponse>>, ApiError> {
    let user = Uuid::parse_str(&q.user_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let grants = state.store.grants_for(user)?;
    Ok(Json(
        grants
            .into_iter()
            .map(|g| GrantResponse {
                id: g.id.to_string(),
                target_type: if g.target_type == jotly_core::ShareTarget::Notebook {
                    "notebook".into()
                } else {
                    "note".into()
                },
                target_id: g.target_id.to_string(),
                role: g.role.as_str().to_string(),
                created: g.created.to_rfc3339(),
            })
            .collect(),
    ))
}

// ── Comments ──────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct AddCommentRequest {
    author: String,
    body: String,
    parent_id: Option<String>,
    range_start: Option<u32>,
    range_end: Option<u32>,
}

#[derive(Serialize)]
struct CommentResponse {
    id: String,
    note_id: String,
    parent_id: Option<String>,
    author: String,
    body: String,
    range_start: Option<u32>,
    range_end: Option<u32>,
    resolved: bool,
    created: String,
}

impl From<jotly_core::Comment> for CommentResponse {
    fn from(c: jotly_core::Comment) -> Self {
        Self {
            id: c.id.to_string(),
            note_id: c.note_id.to_string(),
            parent_id: c.parent_id.map(|i| i.to_string()),
            author: c.author,
            body: c.body,
            range_start: c.range_start,
            range_end: c.range_end,
            resolved: c.resolved,
            created: c.created.to_rfc3339(),
        }
    }
}

async fn add_comment(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
    Json(req): Json<AddCommentRequest>,
) -> Result<Json<CommentResponse>, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    let now = chrono::Utc::now();
    let comment = jotly_core::Comment {
        id: Uuid::now_v7(),
        note_id: note,
        parent_id: req
            .parent_id
            .as_deref()
            .and_then(|s| Uuid::parse_str(s).ok()),
        author: req.author,
        body: req.body,
        range_start: req.range_start,
        range_end: req.range_end,
        resolved: false,
        created: now,
        updated: now,
    };
    Ok(Json(state.store.add_comment(comment)?.into()))
}

async fn list_comments(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
) -> Result<Json<Vec<CommentResponse>>, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    Ok(Json(
        state
            .store
            .list_comments(note)?
            .into_iter()
            .map(Into::into)
            .collect(),
    ))
}

#[derive(Deserialize)]
struct ResolveCommentRequest {
    resolved: bool,
}

async fn resolve_comment(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ResolveCommentRequest>,
) -> Result<StatusCode, ApiError> {
    let cid = Uuid::parse_str(&id).map_err(|_| ApiError(StoreError::NotFound))?;
    state.store.resolve_comment(cid, req.resolved)?;
    Ok(StatusCode::NO_CONTENT)
}

// ── Presence ──────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct AwarenessRequest {
    client_id: u64,
    user_name: String,
    color: String,
    cursor: u32,
}

async fn set_awareness(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
    Json(req): Json<AwarenessRequest>,
) -> Result<StatusCode, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    state.store.presence_update(jotly_core::Presence {
        note_id: note,
        client_id: req.client_id,
        user_name: req.user_name,
        color: req.color,
        cursor: req.cursor,
        last_seen_ms: 0,
    })?;
    Ok(StatusCode::NO_CONTENT)
}

async fn get_awareness(
    State(state): State<AppState>,
    Path(note_id): Path<String>,
) -> Result<Json<Vec<jotly_core::Presence>>, ApiError> {
    let note = Uuid::parse_str(&note_id).map_err(|_| ApiError(StoreError::NotFound))?;
    Ok(Json(state.store.presence_snapshot(note)?))
}
