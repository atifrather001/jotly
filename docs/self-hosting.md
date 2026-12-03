# Self-hosting the sync server

Jotly is local-first; sync is optional. To self-host, run the bundled stack.

## Quick start

```bash
docker compose up -d
```

This brings up:

| Service | Purpose | Port |
|---------|---------|------|
| `jotly-server` | axum sync API | 8080 |
| `postgres` | accounts, devices, metadata | 5432 (internal) |
| `minio` | S3-compatible attachment store | 9000 / 9001 console |

The `create-bucket` one-shot job creates the `jotly-attachments` bucket.

## Configuration (server env)

| Variable | Meaning |
|----------|---------|
| `JOTLY_SERVER_ADDR` | listen address (default `127.0.0.1:8080`) |
| `DATABASE_URL` | PostgreSQL connection string |
| `S3_ENDPOINT` / `S3_BUCKET` / `S3_ACCESS_KEY` / `S3_SECRET_KEY` | object storage |
| `SMTP_HOST` / `SMTP_PORT` / `SMTP_USER` / `SMTP_PASS` | invitations (optional) |
| `JWT_SECRET` | session signing |

> The defaults in `docker-compose.yml` are development credentials. Change them
> before exposing the stack to a network.

## API surface

| Route | Method | Purpose |
|-------|--------|---------|
| `/health` | GET | liveness |
| `/auth/register` | POST | create account (Argon2id password hash) |
| `/auth/login` | POST | verify password, issue token |
| `/devices` | GET/POST | list / register devices |
| `/devices/:id` | DELETE | sign out a device remotely |
| `/sync/:note_id/push` | POST | upload a Yjs update |
| `/sync/:note_id/pull` | POST | fetch the delta since a state vector |
| `/sync/:note_id/state-vector` | GET | server state vector (initial-sync cursor) |
| `/e2ee/:note_id` | POST/GET | opaque ciphertext for E2EE notes |
| `/attachments/chunk` | POST | resumable chunk upload (deduped by hash) |
| `/attachments/:hash` | GET | fetch an assembled attachment |
| `/selective` | GET/POST | selective-sync preferences |

## Sync model

- Note bodies are Yjs CRDTs (`yrs`). The server merges updates for plaintext
  notes; clients pull deltas using their state vector, so a dropped connection
  resumes from the last cursor.
- **E2EE notebooks** store only ciphertext; the server never merges or reads them.
  Server-side sharing links are unavailable for E2EE notebooks (shown in the UI).
- Attachments upload in chunks keyed by their content hash; identical content is
  deduplicated automatically and interrupted uploads resume.
- **Selective sync**: choose which notebooks stay offline; others stream on open.

## Production notes

- Use a managed Postgres and an S3 bucket with server-side encryption.
- Terminate TLS at a reverse proxy (Caddy/nginx) and forward to port 8080.
- Run migrations on start (the server applies schema migrations at boot).
- Back up Postgres and the object store together.
