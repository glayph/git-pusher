use crate::models::AppConfig;
use anyhow::{Context, Result};
use keyring::Entry;
use std::fs;
use std::path::PathBuf;

const KEYRING_SERVICE: &str = "com.gitpushstudio.desktop";

pub fn config_path() -> Result<PathBuf> {
    let base = dirs::config_dir().context("Could not locate OS config directory")?;
    let dir = base.join("gitpush-studio");
    fs::create_dir_all(&dir)?;
    Ok(dir.join("config.json"))
}

pub fn load_config() -> AppConfig {
    let Ok(path) = config_path() else {
        return AppConfig::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return AppConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_config(cfg: &AppConfig) -> Result<()> {
    let path = config_path()?;
    let json = serde_json::to_string_pretty(cfg)?;
    fs::write(path, json)?;
    Ok(())
}

/// Store GitHub token securely in the OS Keychain (never plaintext in config.json).
pub fn store_token(account_id: &str, token: &str) -> Result<()> {
    let entry = Entry::new(KEYRING_SERVICE, account_id)?;
    entry
        .set_password(token)
        .context("Failed to store token in OS Keychain")
}

/// Retrieve GitHub token from the OS Keychain.
pub fn load_token(account_id: &str) -> Result<String> {
    let entry = Entry::new(KEYRING_SERVICE, account_id)?;
    entry
        .get_password()
        .context("No token found in OS Keychain for this account")
}

/// Remove GitHub token from the OS Keychain.
pub fn delete_token(account_id: &str) -> Result<()> {
    let entry = Entry::new(KEYRING_SERVICE, account_id)?;
    let _ = entry.delete_credential();
    Ok(())
}

/// Deduplicate `item`, move it to index 0, and truncate `list` to `max_len`.
pub fn push_recent(list: &mut Vec<String>, item: String, max_len: usize) {
    if max_len == 0 {
        list.clear();
        return;
    }
    list.retain(|existing| existing != &item);
    list.insert(0, item);
    list.truncate(max_len);
}
