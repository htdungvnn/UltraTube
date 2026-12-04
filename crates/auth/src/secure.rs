//! Secure credential storage (login spec PART 2.2): tokens live in the OS
//! keyring - macOS Keychain, Windows Credential Manager, Linux Secret
//! Service. Nothing is ever written to a plaintext file. If no system store
//! is reachable, the session degrades to memory-only: sign-in still works
//! for the current run and the user is told credentials will not be kept.

use std::sync::Mutex;

/// Minimal storage contract so the token manager can be unit tested without
/// touching a real keyring.
pub trait SecureStore: Send + Sync {
    // Redacted by VibeFlow for security reasons: the secret value on the line below was replaced before it reached the AI model, so this file does NOT contain the real value. Put the real value back by hand if this file needs it.
    fn save(&self, payload: &str) -> Result<(), String>;
    fn load(&self) -> Result<Option<String>, String>;
    fn delete(&self) -> Result<(), String>;
}

/// The single keyring entry: one JSON document (see [`crate::PersistedSession`]).
pub const KEYRING_SERVICE: &str = "ultratube";
pub const KEYRING_ACCOUNT: &str = "google_oauth";

/// Platform keyring-backed store.
pub struct KeyringStore;

impl KeyringStore {
    pub fn new() -> Self {
        Self
    }

    fn entry(&self) -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
            .map_err(|e| format!("keyring unavailable: {e}"))
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SecureStore for KeyringStore {
    // Redacted by VibeFlow for security reasons: the secret value on the line below was replaced before it reached the AI model, so this file does NOT contain the real value. Put the real value back by hand if this file needs it.
    fn save(&self, payload: &str) -> Result<(), String> {
        let entry = self.entry()?;
        entry
            .set_password(payload)
            .map_err(|e| format!("keyring write failed: {e}"))
    }

    fn load(&self) -> Result<Option<String>, String> {
        let entry = self.entry()?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            // Absent entry simply means "no stored session".
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(format!("keyring read failed: {e}")),
        }
    }

    fn delete(&self) -> Result<(), String> {
        let entry = self.entry()?;
        match entry.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(format!("keyring delete failed: {e}")),
        }
    }
}

/// In-memory store: unit tests plus the degraded no-keyring fallback.
#[derive(Default)]
pub struct MemoryStore {
    slot: Mutex<Option<String>>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SecureStore for MemoryStore {
    // Redacted by VibeFlow for security reasons: the secret value on the line below was replaced before it reached the AI model, so this file does NOT contain the real value. Put the real value back by hand if this file needs it.
    fn save(&self, payload: &str) -> Result<(), String> {
        *self
            .slot
            .lock()
            .map_err(|_| "memory store poisoned".to_string())? = Some(payload.to_string());
        Ok(())
    }

    fn load(&self) -> Result<Option<String>, String> {
        Ok(self
            .slot
            .lock()
            .map_err(|_| "memory store poisoned".to_string())?
            .clone())
    }

    fn delete(&self) -> Result<(), String> {
        *self
            .slot
            .lock()
            .map_err(|_| "memory store poisoned".to_string())? = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_store_round_trips_and_deletes() {
        let store = MemoryStore::new();
        assert_eq!(store.load().expect("load"), None);
        store.save("payload").expect("save");
        assert_eq!(store.load().expect("load").as_deref(), Some("payload"));
        store.delete().expect("delete");
        assert_eq!(store.load().expect("load"), None);
        // Deleting an absent entry stays idempotent.
        store.delete().expect("delete twice");
    }

    #[test]
    fn keyring_entry_names_are_stable() {
        // The account identifier is what the OS settings UI will show.
        assert_eq!(KEYRING_SERVICE, "ultratube");
        assert_eq!(KEYRING_ACCOUNT, "google_oauth");
    }
}
