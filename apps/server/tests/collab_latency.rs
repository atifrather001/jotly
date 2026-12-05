//! Phase 8 acceptance: two users co-edit a note live with < 300 ms update
//! latency (measured over the real HTTP router, in-process).

use std::sync::Arc;
use std::time::Instant;

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use base64::{engine::general_purpose::STANDARD, Engine};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;
use uuid::Uuid;

use jotly_server::store::MemoryStore;
use jotly_server::{router, AppState};
use jotly_sync::NoteDoc;

const LATENCY_BUDGET_MS: u128 = 300;

async fn json_call(app: &Router, method: Method, uri: &str, body: Value) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap();
    let resp = app.clone().oneshot(req).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn two_users_co_edit_under_300ms() {
    let store = Arc::new(MemoryStore::new());
    let app = router(AppState::with_store(store.clone()));
    let note_id = Uuid::now_v7();
    let device_a = Uuid::now_v7();
    let device_b = Uuid::now_v7();

    let mut alice = NoteDoc::new();
    let mut bob = NoteDoc::new();

    let start = Instant::now();

    // Alice types; her update is pushed.
    alice.append("Hello from Alice. ");
    let update_a = alice.encode_full_update().unwrap();
    let (status, _) = json_call(
        &app,
        Method::POST,
        &format!("/sync/{note_id}/push"),
        json!({ "device_id": device_a.to_string(), "update": STANDARD.encode(&update_a) }),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Bob pulls and applies — he now sees Alice's text.
    let sv_b = bob.state_vector();
    let (status, pull) = json_call(
        &app,
        Method::POST,
        &format!("/sync/{note_id}/pull"),
        json!({ "since": STANDARD.encode(&sv_b) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let delta = STANDARD.decode(pull["update"].as_str().unwrap()).unwrap();
    bob.apply_update(&delta).unwrap();
    assert_eq!(bob.text(), "Hello from Alice. ");

    // Bob replies concurrently; his update is pushed.
    bob.append("Bob was here.");
    let update_b = bob.encode_full_update().unwrap();
    let (status, _) = json_call(
        &app,
        Method::POST,
        &format!("/sync/{note_id}/push"),
        json!({ "device_id": device_b.to_string(), "update": STANDARD.encode(&update_b) }),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // Alice pulls Bob's delta; both converge.
    let sv_a = alice.state_vector();
    let (status, pull) = json_call(
        &app,
        Method::POST,
        &format!("/sync/{note_id}/pull"),
        json!({ "since": STANDARD.encode(&sv_a) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let delta = STANDARD.decode(pull["update"].as_str().unwrap()).unwrap();
    alice.apply_update(&delta).unwrap();

    let elapsed = start.elapsed().as_millis();

    // Both edits survived and both replicas agree.
    assert_eq!(alice.text(), bob.text());
    assert!(alice.text().contains("Hello from Alice."));
    assert!(alice.text().contains("Bob was here."));

    // The full bidirectional update exchange is well under the LAN budget.
    assert!(
        elapsed < LATENCY_BUDGET_MS,
        "co-edit exchange took {elapsed} ms (budget {LATENCY_BUDGET_MS} ms)"
    );
}
