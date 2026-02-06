use crate::error::AppError;
use crate::types::AppConfig;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

const CONFIG_FILE: &str = "config.json";
const KEY_FILE: &str = "enc.key";

pub fn ensure_app_dir(app_dir: &Path) -> Result<(), AppError> {
    fs::create_dir_all(app_dir)?;
    Ok(())
}

pub fn load_config(app_dir: &Path) -> Result<AppConfig, AppError> {
    let path = app_dir.join(CONFIG_FILE);
    if !path.exists() {
        return Ok(AppConfig::default());
    }
    let raw = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&raw)?)
}

pub fn save_config(app_dir: &Path, cfg: &AppConfig) -> Result<(), AppError> {
    let path = app_dir.join(CONFIG_FILE);
    let content = serde_json::to_string_pretty(cfg)?;
    fs::write(path, content)?;
    Ok(())
}

fn key_path(app_dir: &Path) -> PathBuf {
    app_dir.join(KEY_FILE)
}

fn load_or_create_key(app_dir: &Path) -> Result<Vec<u8>, AppError> {
    let key_file = key_path(app_dir);
    if key_file.exists() {
        return Ok(fs::read(key_file)?);
    }
    let key = Uuid::new_v4().as_bytes().to_vec();
    fs::write(key_file, &key)?;
    Ok(key)
}

pub fn encrypt_and_store_secret(app_dir: &Path, name: &str, value: &str) -> Result<String, AppError> {
    let key = load_or_create_key(app_dir)?;
    let encrypted = xor_bytes(value.as_bytes(), &key);
    let secret_file = app_dir.join(format!("secret_{}.enc", name));
    fs::write(secret_file, STANDARD.encode(encrypted))?;
    Ok(format!("secret:{}", name))
}

pub fn read_secret(app_dir: &Path, name: &str) -> Result<Option<String>, AppError> {
    let key = load_or_create_key(app_dir)?;
    let secret_file = app_dir.join(format!("secret_{}.enc", name));
    if !secret_file.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(secret_file)?;
    let decoded = STANDARD
        .decode(raw.as_bytes())
        .map_err(|e| AppError::Msg(format!("failed to decode secret: {e}")))?;
    let decrypted = xor_bytes(&decoded, &key);
    Ok(Some(String::from_utf8_lossy(&decrypted).to_string()))
}

fn xor_bytes(input: &[u8], key: &[u8]) -> Vec<u8> {
    input
        .iter()
        .enumerate()
        .map(|(i, b)| b ^ key[i % key.len()])
        .collect()
}
