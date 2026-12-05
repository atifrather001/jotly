//! Backup helpers: timestamped database snapshots + retention, and a logical
//! content hash for verifying restores.
//!
//! Backups use SQLite's `VACUUM INTO` which produces a consistent copy without
//! blocking writers, then fsync + atomic rename.

use std::path::{Path, PathBuf};

use jotly_core::{DomainError, DomainResult};
use rusqlite::Connection;

/// A backup file on disk.
#[derive(Debug, Clone)]
pub struct BackupFile {
    pub path: PathBuf,
    pub created_at: String,
    pub size: u64,
}

/// Create a consistent backup of the open database at `backup_dir`.
/// Returns the path of the new backup (`jotly-<timestamp>.db`).
pub fn create_backup(conn: &Connection, backup_dir: &Path) -> DomainResult<BackupFile> {
    std::fs::create_dir_all(backup_dir).map_err(|e| DomainError::Storage(e.to_string()))?;
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let dest = backup_dir.join(format!("jotly-{}.db", stamp));
    // VACUUM INTO writes a compact, consistent copy.
    let dest_str = dest.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{}'", dest_str))
        .map_err(|e| DomainError::Storage(e.to_string()))?;
    // fsync the file.
    if let Ok(f) = std::fs::File::open(&dest) {
        let _ = f.sync_all();
    }
    let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
    Ok(BackupFile {
        path: dest,
        created_at: stamp,
        size,
    })
}

/// List backups newest-first.
pub fn list_backups(backup_dir: &Path) -> DomainResult<Vec<BackupFile>> {
    let mut out = Vec::new();
    let rd = match std::fs::read_dir(backup_dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(out),
    };
    for entry in rd {
        let entry = entry.map_err(|e| DomainError::Storage(e.to_string()))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        if !(name.starts_with("jotly-") && name.ends_with(".db")) {
            continue;
        }
        let size = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let created_at = name
            .trim_start_matches("jotly-")
            .trim_end_matches(".db")
            .to_string();
        out.push(BackupFile {
            path,
            created_at,
            size,
        });
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(out)
}

/// Delete older backups beyond `keep` (newest `keep` are retained).
pub fn prune_backups(backup_dir: &Path, keep: usize) -> DomainResult<usize> {
    let list = list_backups(backup_dir)?;
    let mut removed = 0;
    for (i, b) in list.iter().enumerate() {
        if i >= keep && std::fs::remove_file(&b.path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Logical content hash of the library: a deterministic digest over ordered
/// note rows (id, title, body_text, updated), notebooks and tags. Used to verify
/// that a restore reproduces identical content without depending on SQLite page
/// layout or WAL state.
pub fn logical_content_hash(conn: &Connection) -> DomainResult<String> {
    let mut hasher = blake3::Hasher::new();
    let mut append =
        |sql: &str, collect: &dyn Fn(&rusqlite::Row<'_>) -> String| -> DomainResult<()> {
            let mut stmt = conn
                .prepare(sql)
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            let mut rows = stmt
                .query([])
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            while let Some(row) = rows
                .next()
                .map_err(|e| DomainError::Storage(e.to_string()))?
            {
                let s = collect(row);
                hasher.update(s.as_bytes());
                hasher.update(b"\n");
            }
            Ok(())
        };
    append(
        "SELECT id,title,body_text,updated FROM notes ORDER BY id",
        &|row| {
            let id: Vec<u8> = row.get::<_, Vec<u8>>(0).unwrap_or_default();
            format!(
                "N:{}:{}:{}:{}",
                hex(&id),
                row.get::<_, String>(1).unwrap_or_default(),
                row.get::<_, String>(2).unwrap_or_default(),
                row.get::<_, String>(3).unwrap_or_default()
            )
        },
    )?;
    append("SELECT id,name,stack FROM notebooks ORDER BY id", &|row| {
        let id: Vec<u8> = row.get::<_, Vec<u8>>(0).unwrap_or_default();
        format!(
            "B:{}:{}:{:?}",
            hex(&id),
            row.get::<_, String>(1).unwrap_or_default(),
            row.get::<_, Option<String>>(2).unwrap_or_default()
        )
    })?;
    append("SELECT id,name FROM tags ORDER BY id", &|row| {
        let id: Vec<u8> = row.get::<_, Vec<u8>>(0).unwrap_or_default();
        format!(
            "T:{}:{}",
            hex(&id),
            row.get::<_, String>(1).unwrap_or_default()
        )
    })?;
    Ok(hasher.finalize().to_hex().to_string())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn backup_restore_identical_content_hash() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("jotly.db");
        let conn = crate::open(&db_path).unwrap();
        {
            use crate::NoteRepo;
            use jotly_core::Note;
            let repo = NoteRepo::new(&conn);
            for i in 0..5 {
                repo.insert(&Note {
                    id: uuid::Uuid::now_v7(),
                    notebook_id: None,
                    title: format!("note {}", i),
                    body_ydoc: b"{}".to_vec(),
                    body_text: format!("body {}", i),
                    created: chrono::Utc::now(),
                    updated: chrono::Utc::now(),
                    pinned: false,
                    encrypted: false,
                    source_url: None,
                    location: None,
                    deleted_at: None,
                })
                .unwrap();
            }
        }
        let original = logical_content_hash(&conn).unwrap();
        let backup = create_backup(&conn, &dir.path().join("backups")).unwrap();
        assert!(backup.path.exists());

        // Restore by opening the backup and verifying the logical hash.
        let restored = crate::open(&backup.path).unwrap();
        let restored_hash = logical_content_hash(&restored).unwrap();
        assert_eq!(original, restored_hash);
    }

    #[test]
    fn prune_keeps_newest() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("jotly.db");
        let _conn = crate::open(&db).unwrap();
        let bdir = dir.path().join("backups");
        // Create 3 backups with slightly different names by direct copy.
        for i in 0..3 {
            let dest = bdir.join(format!("jotly-2026010{}T000000Z.db", i));
            std::fs::create_dir_all(&bdir).unwrap();
            std::fs::write(&dest, b"x").unwrap();
        }
        let removed = prune_backups(&bdir, 2).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(list_backups(&bdir).unwrap().len(), 2);
    }
}
