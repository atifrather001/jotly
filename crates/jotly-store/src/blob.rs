//! Content-addressed attachment blob store.
//!
//! Attachments are stored on disk as files named by their BLAKE3 hash, never
//! inside SQLite. Writes are atomic: data goes to a temp file in the store
//! root, is fsynced, then renamed into place. Identical content is deduplicated
//! automatically because the filename is the content hash.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use jotly_core::{DomainError, DomainResult};

/// A content-addressed blob store rooted at a directory.
#[derive(Debug, Clone)]
pub struct BlobStore {
    root: PathBuf,
}

/// Result of writing a blob.
#[derive(Debug, Clone)]
pub struct StoredBlob {
    /// BLAKE3 hash (hex).
    pub hash: String,
    /// Size in bytes.
    pub size: u64,
    /// Absolute path to the stored file.
    pub path: PathBuf,
    /// True when an identical blob already existed (no write performed).
    pub deduplicated: bool,
}

impl BlobStore {
    /// Create (or open) a store at `root`. The two-level `ab/cd` layout keeps
    /// directories small with many files.
    pub fn new<P: AsRef<Path>>(root: P) -> DomainResult<Self> {
        let root = root.as_ref().to_path_buf();
        std::fs::create_dir_all(root.join("blobs"))
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        std::fs::create_dir_all(root.join("tmp"))
            .map_err(|e| DomainError::Storage(e.to_string()))?;
        Ok(Self { root })
    }

    /// Root directory of the store.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Hash bytes and compute their BLAKE3 content address.
    pub fn hash_bytes(data: &[u8]) -> String {
        blake3::hash(data).to_hex().to_string()
    }

    /// Hash a file by streaming it.
    pub fn hash_file(path: &Path) -> DomainResult<String> {
        let mut f = std::fs::File::open(path).map_err(|e| DomainError::Storage(e.to_string()))?;
        let mut hasher = blake3::Hasher::new();
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = f
                .read(&mut buf)
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
        Ok(hasher.finalize().to_hex().to_string())
    }

    /// Path for a hash: `<root>/blobs/<ab>/<cd>/<full-hash>`.
    pub fn path_for(&self, hash: &str) -> DomainResult<PathBuf> {
        if hash.len() < 4 {
            return Err(DomainError::Invalid("hash too short".into()));
        }
        Ok(self
            .root
            .join("blobs")
            .join(&hash[0..2])
            .join(&hash[2..4])
            .join(hash))
    }

    /// Check whether a blob exists.
    pub fn contains(&self, hash: &str) -> bool {
        self.path_for(hash).map(|p| p.exists()).unwrap_or(false)
    }

    /// Store bytes atomically, deduplicating by content hash.
    pub fn put_bytes(&self, data: &[u8]) -> DomainResult<StoredBlob> {
        let hash = Self::hash_bytes(data);
        let dest = self.path_for(&hash)?;
        if dest.exists() {
            let size = std::fs::metadata(&dest)
                .map(|m| m.len())
                .unwrap_or(data.len() as u64);
            return Ok(StoredBlob {
                hash,
                size,
                path: dest,
                deduplicated: true,
            });
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DomainError::Storage(e.to_string()))?;
        }
        // temp file in tmp/, fsync, rename
        let tmp = self
            .root
            .join("tmp")
            .join(format!("{}.tmp", uuid::Uuid::now_v7()));
        {
            let mut f =
                std::fs::File::create(&tmp).map_err(|e| DomainError::Storage(e.to_string()))?;
            f.write_all(data)
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            f.sync_all()
                .map_err(|e| DomainError::Storage(e.to_string()))?;
        }
        std::fs::rename(&tmp, &dest).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            DomainError::Storage(e.to_string())
        })?;
        Ok(StoredBlob {
            hash,
            size: data.len() as u64,
            path: dest,
            deduplicated: false,
        })
    }

    /// Store an existing file atomically (streamed), deduplicating by hash.
    pub fn put_file(&self, src: &Path) -> DomainResult<StoredBlob> {
        let hash = Self::hash_file(src)?;
        let dest = self.path_for(&hash)?;
        if dest.exists() {
            let size = std::fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
            return Ok(StoredBlob {
                hash,
                size,
                path: dest,
                deduplicated: true,
            });
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| DomainError::Storage(e.to_string()))?;
        }
        let tmp = self
            .root
            .join("tmp")
            .join(format!("{}.tmp", uuid::Uuid::now_v7()));
        std::fs::copy(src, &tmp).map_err(|e| DomainError::Storage(e.to_string()))?;
        {
            // Windows needs write access to flush a file, so open it writable.
            let f = std::fs::OpenOptions::new()
                .write(true)
                .open(&tmp)
                .map_err(|e| DomainError::Storage(e.to_string()))?;
            f.sync_all()
                .map_err(|e| DomainError::Storage(e.to_string()))?;
        }
        let size = std::fs::metadata(&tmp).map(|m| m.len()).unwrap_or(0);
        std::fs::rename(&tmp, &dest).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            DomainError::Storage(e.to_string())
        })?;
        Ok(StoredBlob {
            hash,
            size,
            path: dest,
            deduplicated: false,
        })
    }

    /// Read a blob's bytes.
    pub fn get_bytes(&self, hash: &str) -> DomainResult<Vec<u8>> {
        let path = self.path_for(hash)?;
        std::fs::read(&path).map_err(|e| DomainError::NotFound(format!("blob {}: {}", hash, e)))
    }

    /// Total bytes used by all blobs (for Settings "library size").
    pub fn total_size(&self) -> DomainResult<u64> {
        let blobs = self.root.join("blobs");
        let mut total = 0u64;
        for entry in walk(&blobs)? {
            if entry.is_file() {
                total += std::fs::metadata(&entry).map(|m| m.len()).unwrap_or(0);
            }
        }
        Ok(total)
    }
}

fn walk(dir: &Path) -> DomainResult<Vec<PathBuf>> {
    let mut out = Vec::new();
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(out),
    };
    for entry in rd {
        let entry = entry.map_err(|e| DomainError::Storage(e.to_string()))?;
        let path = entry.path();
        if path.is_dir() {
            out.extend(walk(&path)?);
        } else {
            out.push(path);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_get_dedupe_and_atomic() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();

        let a = store.put_bytes(b"hello attachment").unwrap();
        assert!(!a.deduplicated);
        assert_eq!(a.size, 16);
        assert!(store.contains(&a.hash));

        // Same content dedupes.
        let b = store.put_bytes(b"hello attachment").unwrap();
        assert!(b.deduplicated);
        assert_eq!(a.hash, b.hash);

        // Different content is distinct.
        let c = store.put_bytes(b"other").unwrap();
        assert_ne!(a.hash, c.hash);

        assert_eq!(store.get_bytes(&a.hash).unwrap(), b"hello attachment");
        assert!(store.total_size().unwrap() >= 16);
    }

    #[test]
    fn missing_blob_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let err = store.get_bytes("deadbeef").unwrap_err();
        assert!(matches!(err, DomainError::NotFound(_)));
    }

    #[test]
    fn put_file_matches_bytes_hash() {
        let dir = tempfile::tempdir().unwrap();
        let store = BlobStore::new(dir.path()).unwrap();
        let src = dir.path().join("src.bin");
        std::fs::write(&src, b"file payload").unwrap();
        let a = store.put_file(&src).unwrap();
        assert_eq!(a.hash, BlobStore::hash_bytes(b"file payload"));
        assert_eq!(store.get_bytes(&a.hash).unwrap(), b"file payload");
    }
}
