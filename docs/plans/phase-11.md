# Phase 11 Plan: Optional AI assistant

## Scope
Opt-in assistance that never compromises privacy: summarize, extract action
items, suggest tags, ask-your-notes. Off by default, per-feature opt-in,
provider-agnostic (local model or the user's own key).

## Files / crates touched
- `crates/jotly-ai/src/lib.rs` — `AiSettings`, `AiFeature`, `NoteContext`,
  `build_prompt`, `parse_tags`, `parse_action_items`, `check_sendable`
  guardrails, `Provider` trait + `MockProvider`.
- `apps/desktop/src-tauri/src/commands.rs` — `ai_get_settings`,
  `ai_set_settings`, `ai_build_prompt`, `ai_apply_tags`,
  `ai_apply_action_items`.
- `apps/desktop/src-tauri/src/app_state.rs` — in-memory settings + `ai.json`
  persistence, loaded at startup.
- `apps/desktop/src/components/AiPanel.tsx` — summarize / action items / tags.
- `apps/desktop/src/views/SettingsView.tsx` — AI section.

## Design
- Nothing is sent unless the master switch *and* the specific feature are on.
- Encrypted notes are refused in Rust before a prompt is built.
- Context is truncated to a byte budget, char-safe.
- The WebView performs the HTTP call to the configured OpenAI-compatible
  endpoint; the Rust core owns guardrails, prompt construction and parsing, so
  the risky logic is unit-tested.

## Acceptance criteria
- Off by default; per-feature opt-in enforced.
- Encrypted notes never sent.
- Tags and action items parse into clean, deduplicated results.
