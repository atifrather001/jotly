//! Optional, privacy-first AI assistant.
//!
//! Design constraints (brief §5.15):
//! - **Off by default.** Every feature (summarize, action items, tags, ask) is
//!   individually opt-in.
//! - **Provider-agnostic.** The app builds prompts and parses responses; the
//!   user supplies a local endpoint (Ollama/llama.cpp) or their own API key.
//! - **Guardrails.** Encrypted notes are never sent, and a context budget caps
//!   what leaves the device.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// The assistant features. Each is independently opt-in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AiFeature {
    Summarize,
    ExtractActionItems,
    SuggestTags,
    AskNotes,
}

impl AiFeature {
    pub fn key(&self) -> &'static str {
        match self {
            AiFeature::Summarize => "summarize",
            AiFeature::ExtractActionItems => "action_items",
            AiFeature::SuggestTags => "suggest_tags",
            AiFeature::AskNotes => "ask_notes",
        }
    }
}

#[derive(Debug, Error)]
pub enum AiError {
    #[error("AI features are disabled")]
    Disabled,
    #[error("feature not enabled: {0}")]
    FeatureDisabled(String),
    #[error("note is encrypted and may not be sent")]
    EncryptedNote,
    #[error("context too large ({size} > {limit} bytes)")]
    ContextTooLarge { size: usize, limit: usize },
    #[error("provider error: {0}")]
    Provider(String),
    #[error("response parse error: {0}")]
    Parse(String),
}

/// Assistant settings. Disabled by default.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiSettings {
    /// Master switch. False by default.
    pub enabled: bool,
    /// OpenAI-compatible base URL (e.g. `http://localhost:11434/v1`).
    pub base_url: String,
    /// Model id.
    pub model: String,
    /// Per-feature opt-in.
    pub features: std::collections::HashMap<String, bool>,
    /// Maximum bytes of note context sent to the provider.
    pub max_context_bytes: usize,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: "http://localhost:11434/v1".to_string(),
            model: "llama3.1".to_string(),
            features: std::collections::HashMap::new(),
            max_context_bytes: 8 * 1024,
        }
    }
}

impl AiSettings {
    pub fn feature_enabled(&self, feature: AiFeature) -> bool {
        self.enabled && self.features.get(feature.key()).copied().unwrap_or(false)
    }
}

/// What may be sent to a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteContext {
    pub title: String,
    pub body: String,
    pub encrypted: bool,
}

impl From<&jotly_core::Note> for NoteContext {
    fn from(n: &jotly_core::Note) -> Self {
        Self {
            title: n.title.clone(),
            body: n.body_text.clone(),
            encrypted: n.encrypted,
        }
    }
}

/// A built prompt, ready to send to the configured provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuiltPrompt {
    pub system: String,
    pub user: String,
    pub feature: String,
}

/// Guardrail: decide whether context may leave the device.
pub fn check_sendable(
    settings: &AiSettings,
    feature: AiFeature,
    ctx: &NoteContext,
) -> Result<(), AiError> {
    if !settings.enabled {
        return Err(AiError::Disabled);
    }
    if !settings.feature_enabled(feature) {
        return Err(AiError::FeatureDisabled(feature.key().to_string()));
    }
    if ctx.encrypted {
        return Err(AiError::EncryptedNote);
    }
    let size = ctx.title.len() + ctx.body.len();
    if size > settings.max_context_bytes {
        return Err(AiError::ContextTooLarge {
            size,
            limit: settings.max_context_bytes,
        });
    }
    Ok(())
}

/// Truncate context to the configured byte budget (char-boundary safe).
pub fn bound_context(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_string();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// Build the prompt for a feature.
pub fn build_prompt(
    settings: &AiSettings,
    feature: AiFeature,
    ctx: &NoteContext,
) -> Result<BuiltPrompt, AiError> {
    check_sendable(settings, feature, ctx)?;
    let body = bound_context(&ctx.body, settings.max_context_bytes);
    let (system, user) = match feature {
        AiFeature::Summarize => (
            "You summarize notes concisely. Reply with 3-6 bullet points, no preamble.".to_string(),
            format!("Title: {}\n\n{}", ctx.title, body),
        ),
        AiFeature::ExtractActionItems => (
            "You extract action items. Reply with one task per line, starting with \"- \". No preamble."
                .to_string(),
            format!("Extract action items from this note.\nTitle: {}\n\n{}", ctx.title, body),
        ),
        AiFeature::SuggestTags => (
            "You suggest tags. Reply with a comma-separated list of 3-8 lowercase tags. No preamble."
                .to_string(),
            format!("Suggest tags for this note.\nTitle: {}\n\n{}", ctx.title, body),
        ),
        AiFeature::AskNotes => (
            "You answer questions using only the notes provided. If the answer is not present, say so."
                .to_string(),
            body,
        ),
    };
    Ok(BuiltPrompt {
        system,
        user,
        feature: feature.key().to_string(),
    })
}

/// Parse a tag-suggestion response into a clean, deduplicated list.
pub fn parse_tags(response: &str) -> Vec<String> {
    response
        .split([',', '\n', ';'])
        .map(|t| {
            t.trim()
                .trim_start_matches("- ")
                .trim_start_matches('#')
                .trim()
                .to_lowercase()
        })
        .filter(|t| !t.is_empty() && t.len() <= 32)
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// Parse an action-items response into task titles.
pub fn parse_action_items(response: &str) -> Vec<String> {
    response
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches("- ")
                .trim_start_matches("* ")
                .trim()
                .to_string()
        })
        .filter(|l| !l.is_empty())
        .collect()
}

/// A provider that can complete a prompt. The desktop calls an OpenAI-compatible
/// endpoint from the WebView; this trait keeps the logic testable offline.
pub trait Provider {
    fn complete(&self, system: &str, user: &str) -> Result<String, AiError>;
}

/// Deterministic mock provider for tests.
pub struct MockProvider {
    pub reply: String,
}

impl Provider for MockProvider {
    fn complete(&self, _system: &str, _user: &str) -> Result<String, AiError> {
        Ok(self.reply.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jotly_core::Note;
    use uuid::Uuid;

    fn note(body: &str, encrypted: bool) -> Note {
        Note {
            id: Uuid::now_v7(),
            notebook_id: None,
            title: "Test note".into(),
            body_ydoc: body.as_bytes().to_vec(),
            body_text: body.to_string(),
            created: chrono::Utc::now(),
            updated: chrono::Utc::now(),
            pinned: false,
            encrypted,
            source_url: None,
            location: None,
            deleted_at: None,
        }
    }

    fn enabled_settings() -> AiSettings {
        let mut s = AiSettings {
            enabled: true,
            ..Default::default()
        };
        for f in [
            AiFeature::Summarize,
            AiFeature::ExtractActionItems,
            AiFeature::SuggestTags,
            AiFeature::AskNotes,
        ] {
            s.features.insert(f.key().to_string(), true);
        }
        s
    }

    #[test]
    fn disabled_by_default() {
        let s = AiSettings::default();
        assert!(!s.enabled);
        let ctx = NoteContext::from(&note("hello", false));
        assert!(matches!(
            check_sendable(&s, AiFeature::Summarize, &ctx),
            Err(AiError::Disabled)
        ));
    }

    #[test]
    fn each_feature_is_individually_opt_in() {
        let mut s = AiSettings {
            enabled: true,
            ..Default::default()
        };
        s.features.insert("summarize".into(), true);
        let ctx = NoteContext::from(&note("hello", false));
        assert!(check_sendable(&s, AiFeature::Summarize, &ctx).is_ok());
        assert!(matches!(
            check_sendable(&s, AiFeature::SuggestTags, &ctx),
            Err(AiError::FeatureDisabled(_))
        ));
    }

    #[test]
    fn encrypted_notes_are_never_sent() {
        let s = enabled_settings();
        let ctx = NoteContext::from(&note("secret", true));
        assert!(matches!(
            check_sendable(&s, AiFeature::Summarize, &ctx),
            Err(AiError::EncryptedNote)
        ));
        assert!(build_prompt(&s, AiFeature::Summarize, &ctx).is_err());
    }

    #[test]
    fn oversized_context_is_rejected_and_truncated() {
        let mut s = enabled_settings();
        s.max_context_bytes = 10;
        let ctx = NoteContext::from(&note(&"x".repeat(100), false));
        assert!(matches!(
            check_sendable(&s, AiFeature::Summarize, &ctx),
            Err(AiError::ContextTooLarge { .. })
        ));
        // Bounding itself is char-safe and bounded.
        let bounded = bound_context(&"héllo wörld".repeat(50), 20);
        assert!(bounded.len() <= 20 + 3);
    }

    #[test]
    fn prompt_contains_context_and_instructions() {
        let s = enabled_settings();
        let ctx = NoteContext::from(&note("Body text here", false));
        let p = build_prompt(&s, AiFeature::ExtractActionItems, &ctx).unwrap();
        assert!(p.user.contains("Body text here"));
        assert!(p.system.to_lowercase().contains("action items"));
        assert_eq!(p.feature, "action_items");
    }

    #[test]
    fn parse_tags_normalizes_and_dedupes() {
        let tags = parse_tags("- Work, #urgent\nplanning, Work, , very-long-tag-name-that-exceeds-thirty-two-characters");
        assert_eq!(tags, vec!["planning", "urgent", "work"]);
    }

    #[test]
    fn parse_action_items_strips_bullets() {
        let items = parse_action_items("- Write the spec\n* Review PR\n\n- Ship it");
        assert_eq!(items, vec!["Write the spec", "Review PR", "Ship it"]);
    }

    #[test]
    fn mock_provider_returns_reply() {
        let p = MockProvider {
            reply: "- item one".into(),
        };
        let out = p.complete("sys", "user").unwrap();
        assert_eq!(out, "- item one");
        assert_eq!(parse_action_items(&out), vec!["item one"]);
    }
}
