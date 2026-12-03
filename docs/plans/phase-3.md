# Phase 3 Plan: Attachments, PDFs, OCR

## Scope
Attachment store (content-addressed BLAKE3 files on disk, not in DB), previews,
thumbnails, PDF viewer + annotations, PDF text extraction, native OCR on both
OSes (macOS Vision, Windows.Media.Ocr), search inside images/PDFs with hit
boxes, audio recording, sketch block.

## Files / crates touched
- `crates/jotly-store/src/lib.rs` — `BlobStore` (content-addressed attachment
  files, temp-then-rename atomic writes, BLAKE3 dedupe) + `AttachmentRepo`.
- `crates/jotly-ocr/src/lib.rs` — `OcrEngine` trait, `OcrQueue` (bounded,
  low-priority worker), PDF text extraction helper, searchable hit-box model.
- `apps/desktop/src-tauri/src/commands.rs` — attachment + OCR + PDF commands.
- `apps/desktop/src/` — attachment panel, audio recorder, sketch canvas.
- `docs/plans/phase-3.md` — this file.
- `CHANGELOG.md` — phase entry.

## Risks
- Native OCR bindings are platform-specific and may need provider toolchains;
  the pipeline is tested with a deterministic mock engine so search indexing is
  verified regardless of the platform engine.
- PDF rendering uses pdf.js on the frontend (lazy); text extraction is pure Rust.
- Memory budget with 300 PDFs: thumbnails are generated lazily and cached.

## Acceptance criteria
- Text in a photographed receipt and a scanned PDF is found by search
  (verified via mock engine + FTS integration test that indexes `ocr_text`).
- Attachment dedupe by BLAKE3 hash and atomic writes (temp + rename).
- OCR jobs are queued in a bounded low-priority worker and can be paused.
- Memory budget holds with 300 PDFs (bench harness).
