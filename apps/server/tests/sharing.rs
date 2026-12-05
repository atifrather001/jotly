//! Phase 8 acceptance: sharing links, revocation, expiry, passwords, comments
//! and presence — exercised through the real axum router.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use jotly_server::store::{MemoryStore, ServerStore};
use jotly_server::{router, AppState};
use jotly_sync::NoteDoc;

struct Harness {
    app: Router,
    #[allow(dead_code)]
    store: Arc<MemoryStore>,
    note_id: Uuid,
}

async fn harness() -> Harness {
    let store = Arc::new(MemoryStore::new());
    let note_id = Uuid::now_v7();
    let mut doc = NoteDoc::new();
    doc.append("Shared note body");
    store
        .push_body_update(note_id, Uuid::now_v7(), &doc.encode_full_update().unwrap())
        .unwrap();
    let app = router(AppState::with_store(store.clone()));
    Harness {
        app,
        store,
        note_id,
    }
}

async fn call(app: &Router, method: Method, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let req = match body {
        Some(v) => {
            builder = builder.header("content-type", "application/json");
            builder.body(Body::from(v.to_string())).unwrap()
        }
        None => builder.body(Body::empty()).unwrap(),
    };
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, json)
}

#[tokio::test]
async fn revoking_a_link_blocks_access_immediately() {
    let h = harness().await;

    // Create a public link.
    let (status, share) = call(
        &h.app,
        Method::POST,
        "/shares",
        Some(json!({ "target_type": "note", "target_id": h.note_id.to_string() })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "create share failed: {share:?}");
    let token = share["token"].as_str().unwrap().to_string();
    let share_id = share["id"].as_str().unwrap().to_string();

    // It works while active.
    let (status, body) = call(&h.app, Method::GET, &format!("/shares/{token}"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["text"], "Shared note body");

    // Revoke, then access is blocked immediately (404).
    let (status, _) = call(&h.app, Method::DELETE, &format!("/shares/{share_id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, _) = call(&h.app, Method::GET, &format!("/shares/{token}"), None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "revoked link must be blocked immediately"
    );
}

#[tokio::test]
async fn expired_and_unknown_links_are_blocked() {
    let h = harness().await;

    // Already expired.
    let (_, share) = call(
        &h.app,
        Method::POST,
        "/shares",
        Some(json!({ "target_type": "note", "target_id": h.note_id.to_string(), "expires_in_secs": -10 })),
    )
    .await;
    let token = share["token"].as_str().unwrap().to_string();
    let (status, _) = call(&h.app, Method::GET, &format!("/shares/{token}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Unknown token.
    let (status, _) = call(&h.app, Method::GET, "/shares/doesnotexist", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn password_protected_link_requires_correct_password() {
    let h = harness().await;
    let (_, share) = call(
        &h.app,
        Method::POST,
        "/shares",
        Some(json!({ "target_type": "note", "target_id": h.note_id.to_string(), "password": "s3cret" })),
    )
    .await;
    let token = share["token"].as_str().unwrap().to_string();

    let (status, _) = call(&h.app, Method::GET, &format!("/shares/{token}"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _) = call(
        &h.app,
        Method::GET,
        &format!("/shares/{token}?password=wrong"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body) = call(
        &h.app,
        Method::GET,
        &format!("/shares/{token}?password=s3cret"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["text"], "Shared note body");
}

#[tokio::test]
async fn user_grants_appear_in_shared_with_me() {
    let h = harness().await;
    let grantee = Uuid::now_v7();

    let (status, _) = call(
        &h.app,
        Method::POST,
        "/shares/grant",
        Some(json!({
            "target_type": "note",
            "target_id": h.note_id.to_string(),
            "grantee_id": grantee.to_string(),
            "role": "comment"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, list) = call(
        &h.app,
        Method::GET,
        &format!("/shares/shared-with-me?user_id={grantee}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = list.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["role"], "comment");
    assert_eq!(items[0]["target_id"], h.note_id.to_string());
}

#[tokio::test]
async fn comments_can_be_added_listed_and_resolved() {
    let h = harness().await;

    let (status, c) = call(
        &h.app,
        Method::POST,
        &format!("/notes/{}/comments", h.note_id),
        Some(json!({
            "author": "Avery",
            "body": "Please clarify this paragraph.",
            "range_start": 0,
            "range_end": 6
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "add comment failed: {c:?}");
    let comment_id = c["id"].as_str().unwrap().to_string();
    assert_eq!(c["resolved"], false);

    let (status, list) = call(
        &h.app,
        Method::GET,
        &format!("/notes/{}/comments", h.note_id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 1);

    let (status, _) = call(
        &h.app,
        Method::POST,
        &format!("/comments/{comment_id}/resolve"),
        Some(json!({ "resolved": true })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = call(
        &h.app,
        Method::GET,
        &format!("/notes/{}/comments", h.note_id),
        None,
    )
    .await;
    assert_eq!(list[0]["resolved"], true);
}

#[tokio::test]
async fn presence_is_shared_per_note() {
    let h = harness().await;
    let other_note = Uuid::now_v7();

    let (status, _) = call(
        &h.app,
        Method::POST,
        &format!("/collab/{}/awareness", h.note_id),
        Some(json!({ "client_id": 42, "user_name": "Avery", "color": "#6E8137", "cursor": 12 })),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, list) = call(
        &h.app,
        Method::GET,
        &format!("/collab/{}/awareness", h.note_id),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = list.as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["user_name"], "Avery");
    assert_eq!(items[0]["cursor"], 12);

    // Presence is scoped per note.
    let (_, other) = call(
        &h.app,
        Method::GET,
        &format!("/collab/{other_note}/awareness"),
        None,
    )
    .await;
    assert_eq!(other.as_array().unwrap().len(), 0);
}
