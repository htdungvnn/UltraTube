use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use ultratube_core::Result;

struct Entry {
    key: String,
    path: PathBuf,
    size: u64,
    seq: u64,
}

struct State {
    entries: HashMap<String, Entry>,
    total: u64,
    seq: u64,
}

pub struct BoundedDiskCache {
    dir: PathBuf,
    max_bytes: AtomicU64,
    state: Mutex<State>,
}

impl BoundedDiskCache {
    pub fn open(dir: PathBuf, max_bytes: u64) -> Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let mut state = State {
            entries: HashMap::new(),
            total: 0,
            seq: 0,
        };
        load_existing(&dir, &mut state, max_bytes);
        Ok(Self {
            dir,
            max_bytes: AtomicU64::new(max_bytes),
            state: Mutex::new(state),
        })
    }

    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn max_bytes(&self) -> u64 {
        self.max_bytes.load(Ordering::Relaxed)
    }

    pub fn set_max_bytes(&self, max_bytes: u64) {
        self.max_bytes.store(max_bytes, Ordering::Relaxed);
        if let Ok(mut guard) = self.state.lock() {
            let state = &mut *guard;
            evict(state, max_bytes);
        }
    }

    fn current_max(&self) -> u64 {
        self.max_bytes.load(Ordering::Relaxed)
    }

    pub fn total_bytes(&self) -> u64 {
        self.state.lock().map(|s| s.total).unwrap_or(0)
    }

    pub fn get(&self, key: &str) -> Option<PathBuf> {
        let mut guard = self.state.lock().ok()?;
        let state = &mut *guard;
        let found = {
            let entry = state.entries.get_mut(key)?;
            if entry.path.exists() {
                let seq = state.seq + 1;
                state.seq = seq;
                entry.seq = seq;
                Some(entry.path.clone())
            } else {
                None
            }
        };
        if found.is_none()
            && let Some(entry) = state.entries.remove(key)
        {
            state.total = state.total.saturating_sub(entry.size);
        }
        found
    }

    pub fn put(&self, key: &str, bytes: &[u8]) -> Result<Option<PathBuf>> {
        if bytes.is_empty() || bytes.len() as u64 > self.current_max() {
            return Ok(None);
        }
        let path = self.dir.join(format!("{}.jpg", key));
        let tmp = self.dir.join(format!("{}.tmp", key));
        std::fs::write(&tmp, bytes)?;
        std::fs::rename(&tmp, &path)?;
        let mut guard = self
            .state
            .lock()
            .map_err(|_| ultratube_core::Error::Storage("thumbnail cache lock poisoned".into()))?;
        let state = &mut *guard;
        if let Some(old) = state.entries.get(key) {
            if old.path != path {
                let _ = std::fs::remove_file(&old.path);
            }
            state.total = state.total.saturating_sub(old.size);
        }
        let seq = state.seq + 1;
        state.seq = seq;
        state.entries.insert(
            key.to_string(),
            Entry {
                key: key.to_string(),
                path: path.clone(),
                size: bytes.len() as u64,
                seq,
            },
        );
        state.total += bytes.len() as u64;
        evict(state, self.current_max());
        Ok(Some(path))
    }

    pub fn clear(&self) -> Result<u64> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| ultratube_core::Error::Storage("thumbnail cache lock poisoned".into()))?;
        let freed = state.total;
        for entry in state.entries.values() {
            let _ = std::fs::remove_file(&entry.path);
        }
        state.entries.clear();
        state.total = 0;
        Ok(freed)
    }
}

pub fn cache_key(url: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in url.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn load_existing(dir: &std::path::Path, state: &mut State, max_bytes: u64) {
    let mut files: Vec<(PathBuf, u64, u64)> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for item in rd.flatten() {
            let path = item.path();
            if !path.is_file() || path.extension().is_none_or(|e| e != "jpg") {
                continue;
            }
            let meta = match item.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            files.push((path, meta.len(), modified));
        }
    }
    files.sort_by_key(|(_, _, modified)| *modified);
    for (path, size, _) in files {
        if state.total + size <= max_bytes {
            state.seq += 1;
            let key = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            state.entries.insert(
                key.clone(),
                Entry {
                    key,
                    path: path.clone(),
                    size,
                    seq: state.seq,
                },
            );
            state.total += size;
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn evict(state: &mut State, max_bytes: u64) {
    if state.total <= max_bytes {
        return;
    }
    let mut by_age: Vec<(u64, String, u64, PathBuf)> = state
        .entries
        .values()
        .map(|e| (e.seq, e.key.clone(), e.size, e.path.clone()))
        .collect();
    by_age.sort_by_key(|(seq, _, _, _)| *seq);
    for (_, key, size, path) in by_age {
        if state.total <= max_bytes {
            break;
        }
        let _ = std::fs::remove_file(&path);
        state.entries.remove(&key);
        state.total = state.total.saturating_sub(size);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ultratube-cache-test-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn put_get_roundtrip() {
        let dir = tmpdir("roundtrip");
        let cache = BoundedDiskCache::open(dir.clone(), 1024 * 1024).expect("open");
        let key = cache_key("https://i.ytimg.com/vi/abc/mqdefault.jpg");
        let path = cache
            .put(&key, b"hello-thumbnail")
            .expect("put")
            .expect("stored");
        assert!(path.exists());
        assert_eq!(cache.get(&key), Some(path));
        assert_eq!(cache.total_bytes(), 15);
        let freed = cache.clear().expect("clear");
        assert_eq!(freed, 15);
        assert!(cache.get(&key).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn evicts_oldest_when_over_budget() {
        let dir = tmpdir("evict");
        let cache = BoundedDiskCache::open(dir.clone(), 100).expect("open");
        let k1 = cache_key("url-1");
        let k2 = cache_key("url-2");
        let k3 = cache_key("url-3");
        cache.put(&k1, &[0u8; 40]).expect("put 1");
        cache.put(&k2, &[0u8; 40]).expect("put 2");
        let p1 = cache.get(&k1).expect("k1 present");
        let _ = std::fs::metadata(&p1).expect("meta");
        cache.put(&k3, &[0u8; 40]).expect("put 3");
        assert!(cache.total_bytes() <= 100);
        assert!(
            cache.get(&k2).is_none(),
            "least-recently-used entry (k2, not the just-accessed k1) must be evicted"
        );
        assert!(
            cache.get(&k1).is_some(),
            "recently accessed entry must survive"
        );
        assert!(cache.get(&k3).is_some(), "newest entry must survive");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn budget_shrink_applies_live() {
        let dir = tmpdir("shrink");
        let cache = BoundedDiskCache::open(dir.clone(), 4096).expect("open");
        let k1 = cache_key("shrink-1");
        let k2 = cache_key("shrink-2");
        cache.put(&k1, &[0u8; 40]).expect("put 1");
        cache.put(&k2, &[0u8; 40]).expect("put 2");
        assert_eq!(cache.total_bytes(), 80);
        cache.set_max_bytes(60);
        assert!(
            cache.total_bytes() <= 60,
            "cache must evict down to the new budget"
        );
        assert_eq!(cache.max_bytes(), 60);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_entries_over_capacity() {
        let dir = tmpdir("over");
        let cache = BoundedDiskCache::open(dir.clone(), 10).expect("open");
        assert!(
            cache
                .put(&cache_key("big"), &[0u8; 11])
                .expect("put")
                .is_none()
        );
        assert_eq!(cache.total_bytes(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reload_scans_existing_files() {
        let dir = tmpdir("reload");
        {
            let cache = BoundedDiskCache::open(dir.clone(), 1024).expect("open");
            cache.put(&cache_key("persisted"), &[1u8; 32]).expect("put");
        }
        let cache = BoundedDiskCache::open(dir.clone(), 1024).expect("reopen");
        assert!(cache.get(&cache_key("persisted")).is_some());
        assert_eq!(cache.total_bytes(), 32);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
