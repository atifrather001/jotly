# Multi-stage build for the Jotly sync server.
FROM rust:1-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps/server ./apps/server
COPY apps/desktop/src-tauri/Cargo.toml ./apps/desktop/src-tauri/Cargo.toml
COPY apps/desktop/src-tauri/src ./apps/desktop/src-tauri/src
COPY apps/desktop/src-tauri/build.rs ./apps/desktop/src-tauri/build.rs
COPY tools ./tools
COPY bench ./bench
RUN cargo build --release -p jotly-server --bin jotly-server

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/jotly-server /usr/local/bin/jotly-server
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/jotly-server"]
