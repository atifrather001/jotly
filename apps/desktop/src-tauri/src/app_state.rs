use std::sync::Mutex;
use std::time::Instant;

/// Shared application state owned by Tauri and accessible from commands.
pub struct AppState {
    pub inner: Mutex<AppStateInner>,
}

pub struct AppStateInner {
    pub db_path: Option<std::path::PathBuf>,
    /// Library unlock session (memory only).
    pub session: Session,
    /// Ephemeral co-editing presence.
    pub presence: jotly_sync::PresenceStore,
    /// Loopback web-clipper port + per-install token.
    pub clipper_port: Option<u16>,
    pub clipper_token: Option<String>,
    /// Optional AI assistant settings (off by default).
    pub ai: jotly_ai::AiSettings,
}

/// Unlock session. The derived key lives only in memory and is zeroized on lock.
#[derive(Default)]
pub struct Session {
    pub unlocked: bool,
    pub key: Option<jotly_crypto::SessionKey>,
    pub salt: Option<Vec<u8>>,
    /// Last user activity for auto-lock.
    pub last_activity: Option<Instant>,
    /// Auto-lock timeout in seconds (default 600 = 10 min).
    pub auto_lock_secs: u64,
}

impl Default for AppStateInner {
    fn default() -> Self {
        Self {
            db_path: None,
            session: Session {
                auto_lock_secs: 600,
                ..Default::default()
            },
            presence: jotly_sync::PresenceStore::new(),
            clipper_port: None,
            clipper_token: None,
            ai: jotly_ai::AiSettings::default(),
        }
    }
}

impl AppState {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            inner: Mutex::new(AppStateInner::default()),
        })
    }

    /// Initialize the database path from an app data directory path.
    pub fn init_db_path(
        &self,
        app_data_dir: &std::path::Path,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut inner = self.inner.lock().unwrap();
        if inner.db_path.is_none() {
            std::fs::create_dir_all(app_data_dir)?;
            inner.db_path = Some(app_data_dir.join("jotly.db"));
        }
        Ok(())
    }

    /// Resolve the database path (must be initialized first).
    pub fn db_path(&self) -> Result<std::path::PathBuf, String> {
        let inner = self.inner.lock().unwrap();
        inner
            .db_path
            .clone()
            .ok_or("database not initialized".to_string())
    }

    /// Record a user activity timestamp (for auto-lock).
    pub fn touch(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.session.last_activity = Some(Instant::now());
    }

    /// If auto-lock is due, clear the key and return true.
    pub fn auto_lock_if_idle(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if !inner.session.unlocked || inner.session.auto_lock_secs == 0 {
            return false;
        }
        if let Some(last) = inner.session.last_activity {
            if last.elapsed().as_secs() >= inner.session.auto_lock_secs {
                inner.session.unlocked = false;
                inner.session.key = None; // zeroized on drop
                return true;
            }
        }
        false
    }

    /// Whether the library is unlocked in this session.
    #[allow(dead_code)]
    pub fn is_unlocked(&self) -> bool {
        self.inner.lock().unwrap().session.unlocked
    }

    /// Copy the session key bytes (if unlocked).
    pub fn session_key_bytes(&self) -> Option<Vec<u8>> {
        let inner = self.inner.lock().unwrap();
        inner.session.key.as_ref().map(|k| k.as_bytes().to_vec())
    }

    /// Record the loopback clipper server's port and token.
    pub fn set_clipper(&self, port: u16, token: String) {
        let mut inner = self.inner.lock().unwrap();
        inner.clipper_port = Some(port);
        inner.clipper_token = Some(token);
    }

    /// Replace the AI settings and persist them next to the DB.
    pub fn set_ai_settings(&self, settings: jotly_ai::AiSettings) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        inner.ai = settings.clone();
        if let Some(db) = &inner.db_path {
            if let Some(dir) = db.parent() {
                let path = dir.join("ai.json");
                let json = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
                std::fs::write(path, json).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// Load persisted AI settings from disk (no-op when absent).
    pub fn load_ai_settings(&self) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(db) = &inner.db_path {
            if let Some(dir) = db.parent() {
                if let Ok(bytes) = std::fs::read(dir.join("ai.json")) {
                    if let Ok(settings) = serde_json::from_slice::<jotly_ai::AiSettings>(&bytes) {
                        inner.ai = settings;
                    }
                }
            }
        }
    }

    pub fn ai_settings(&self) -> jotly_ai::AiSettings {
        self.inner.lock().unwrap().ai.clone()
    }

    /// The clipper port + token, if the server is running.
    pub fn clipper_info(&self) -> Option<(u16, String)> {
        let inner = self.inner.lock().unwrap();
        match (inner.clipper_port, inner.clipper_token.clone()) {
            (Some(p), Some(t)) => Some((p, t)),
            _ => None,
        }
    }
}
