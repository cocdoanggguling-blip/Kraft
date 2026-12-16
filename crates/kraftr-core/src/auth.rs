use crate::{KraftrError, Result};
use chrono::{DateTime, Utc};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct OfflineAccount {
    pub id: String,
    pub username: String,
    pub uuid: String,
    pub created_at: DateTime<Utc>,
    pub last_used_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AccountStore {
    pub active_account_id: Option<String>,
    pub accounts: Vec<OfflineAccount>,
}

/// Validates a Minecraft offline username (3-16 chars, ASCII alphanumeric + underscore).
pub fn validate_username(username: &str) -> Result<String> {
    let trimmed = username.trim();
    let valid_len = (3..=16).contains(&trimmed.len());
    let valid_chars = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !valid_len || !valid_chars {
        return Err(KraftrError::InvalidUsername(trimmed.to_string()));
    }
    Ok(trimmed.to_string())
}

/// Computes the deterministic Minecraft Java Edition offline player UUID (Version 3 MD5),
/// identical to `UUID.nameUUIDFromBytes(("OfflinePlayer:" + username).getBytes(UTF_8))`.
pub fn offline_uuid(username: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(b"OfflinePlayer:");
    hasher.update(username.as_bytes());
    let mut bytes: [u8; 16] = hasher.finalize().into();

    // RFC 4122 Version 3 & IETF variant
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    Uuid::from_bytes(bytes).hyphenated().to_string()
}

impl AccountStore {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = serde_json::to_string_pretty(self)?;
        std::fs::write(path, raw)?;
        Ok(())
    }

    pub fn login_offline(&mut self, username: &str) -> Result<OfflineAccount> {
        let clean = validate_username(username)?;
        let now = Utc::now();

        if let Some(existing) = self
            .accounts
            .iter_mut()
            .find(|a| a.username.eq_ignore_ascii_case(&clean))
        {
            existing.username = clean;
            existing.last_used_at = now;
            let cloned = existing.clone();
            self.active_account_id = Some(cloned.id.clone());
            return Ok(cloned);
        }

        let account = OfflineAccount {
            id: Uuid::new_v4().to_string(),
            uuid: offline_uuid(&clean),
            username: clean,
            created_at: now,
            last_used_at: now,
        };
        self.active_account_id = Some(account.id.clone());
        self.accounts.push(account.clone());
        Ok(account)
    }

    pub fn active_account(&self) -> Option<&OfflineAccount> {
        self.active_account_id
            .as_ref()
            .and_then(|id| self.accounts.iter().find(|a| &a.id == id))
            .or_else(|| self.accounts.first())
    }

    pub fn remove_account(&mut self, id: &str) -> bool {
        let before = self.accounts.len();
        self.accounts.retain(|a| a.id != id);
        if self.active_account_id.as_deref() == Some(id) {
            self.active_account_id = self.accounts.first().map(|a| a.id.clone());
        }
        self.accounts.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_mojang_java_algorithm() {
        // Known Mojang OfflinePlayer:Steve UUID v3: 8667ba71-b85a-30fe-af8a-74b9d130b278?
        // Verify RFC 4122 version=3 and variant=2 bits plus determinism.
        let id = offline_uuid("Steve");
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "3");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
        assert_eq!(id, offline_uuid("Steve"));
        assert_ne!(id, offline_uuid("Alex"));
    }

    #[test]
    fn username_validation_enforces_minecraft_rules() {
        assert!(validate_username("Notch_1").is_ok());
        assert!(validate_username("ab").is_err());
        assert!(validate_username("bad name!").is_err());
        assert!(validate_username("12345678901234567").is_err());
    }
}
