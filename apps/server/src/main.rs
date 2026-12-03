use std::net::SocketAddr;

use jotly_server::{router, AppState};
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::new("info"))
        .init();

    let state = AppState::memory();
    let app = router(state);

    let addr: SocketAddr = std::env::var("JOTLY_SERVER_ADDR")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| SocketAddr::from(([127, 0, 0, 1], 8080)));

    info!("Jotly sync server listening on {addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind server address");
    axum::serve(listener, app).await.expect("serve");
}
