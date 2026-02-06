mod engine;
mod error;
mod persistence;
mod process;
mod state;
mod types;

use crate::engine::{EngineAdapter, OpenClawAdapter};
use crate::error::AppError;
use crate::persistence::{encrypt_and_store_secret, ensure_app_dir, load_config, read_secret, save_config};
use crate::process::{push_log, spawn_with_logs};
use crate::state::{AppState, ManagedProcess};
use crate::types::{AppConfig, LogLine, ModelProvider, OpenClawStatus};
use reqwest::blocking::Client;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

fn app_data_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    let base = app
        .path()
        .app_data_dir()
        .map_err(|e| AppError::Msg(format!("failed to resolve app data directory: {e}")))?;
    Ok(base)
}

fn openclaw_install_dir(app: &AppHandle, cfg: &AppConfig) -> Result<PathBuf, AppError> {
    if let Some(path) = &cfg.installed_path {
        return Ok(PathBuf::from(path));
    }
    Ok(app_data_dir(app)?.join("openclaw"))
}

fn set_error(state: &State<'_, AppState>, cfg: &mut AppConfig, message: String) {
    cfg.last_error = Some(message.clone());
    cfg.status = OpenClawStatus::Error;
    push_log(&state.logs, "system", message);
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> AppConfig {
    state.config.lock().expect("config lock poisoned").clone()
}

#[tauri::command]
fn get_logs(state: State<'_, AppState>) -> Vec<LogLine> {
    state.logs.lock().expect("logs lock poisoned").iter().cloned().collect()
}

#[tauri::command]
fn install_openclaw(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config.lock().expect("config lock poisoned");
    let install_dir = openclaw_install_dir(&app, &cfg).map_err(String::from)?;
    let adapter = OpenClawAdapter::new(install_dir.clone());
    let steps = adapter.install().map_err(String::from)?;
    for step in steps {
        let msg = format!("[install:{}] {}", step.step, step.message);
        push_log(&state.logs, "system", msg);
    }

    cfg.installed_path = Some(install_dir.display().to_string());
    cfg.status = OpenClawStatus::Installed;
    cfg.last_error = None;

    let app_dir = app_data_dir(&app).map_err(String::from)?;
    ensure_app_dir(&app_dir).map_err(String::from)?;
    save_config(&app_dir, &cfg).map_err(String::from)?;
    Ok(())
}

#[tauri::command]
fn update_openclaw(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let mut cfg = state.config.lock().expect("config lock poisoned");
    let install_dir = openclaw_install_dir(&app, &cfg).map_err(String::from)?;
    let adapter = OpenClawAdapter::new(install_dir);
    let steps = adapter.update().map_err(String::from)?;
    for step in steps {
        let msg = format!("[update:{}] {}", step.step, step.message);
        push_log(&state.logs, "system", msg);
    }

    cfg.last_error = None;
    let app_dir = app_data_dir(&app).map_err(String::from)?;
    save_config(&app_dir, &cfg).map_err(String::from)?;
    Ok(())
}

#[tauri::command]
fn save_model_config(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: ModelProvider,
    model: String,
    api_key: Option<String>,
) -> Result<(), String> {
    let app_dir = app_data_dir(&app).map_err(String::from)?;
    ensure_app_dir(&app_dir).map_err(String::from)?;

    let mut cfg = state.config.lock().expect("config lock poisoned");
    cfg.selected_model_provider = provider;
    cfg.selected_model = model;

    if let Some(ref key) = api_key {
        let ref_name = encrypt_and_store_secret(&app_dir, "provider_api", key).map_err(String::from)?;
        cfg.api_key_ref = Some(ref_name);
    }

    let install_dir = openclaw_install_dir(&app, &cfg).map_err(String::from)?;
    let adapter = OpenClawAdapter::new(install_dir);
    let decrypted = read_secret(&app_dir, "provider_api").map_err(String::from)?;
    adapter.write_config(&cfg, decrypted).map_err(String::from)?;

    save_config(&app_dir, &cfg).map_err(String::from)?;
    push_log(&state.logs, "system", "Model config saved".to_string());
    Ok(())
}

#[tauri::command]
fn start_service(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    {
        let proc_guard = state.process.lock().expect("process lock poisoned");
        if proc_guard.is_some() {
            return Ok(());
        }
    }

    let mut cfg = state.config.lock().expect("config lock poisoned");
    let install_dir = openclaw_install_dir(&app, &cfg).map_err(String::from)?;
    let adapter = OpenClawAdapter::new(install_dir);

    let (cmd, args) = adapter.start(cfg.port).map_err(String::from)?;
    match spawn_with_logs(&cmd, &args, Arc::clone(&state.logs)) {
        Ok(child) => {
            *state.process.lock().expect("process lock poisoned") = Some(ManagedProcess { child });
            cfg.status = OpenClawStatus::Running;
            cfg.last_error = None;
            let _ = adapter.detect_health(cfg.port);
            let app_dir = app_data_dir(&app).map_err(String::from)?;
            save_config(&app_dir, &cfg).map_err(String::from)?;
            Ok(())
        }
        Err(err) => {
            set_error(&state, &mut cfg, format!("Failed to start process: {err}"));
            let app_dir = app_data_dir(&app).map_err(String::from)?;
            save_config(&app_dir, &cfg).map_err(String::from)?;
            Err(err.to_string())
        }
    }
}

#[tauri::command]
fn stop_service(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let cfg_snapshot = state.config.lock().expect("config lock poisoned").clone();
    let install_dir = openclaw_install_dir(&app, &cfg_snapshot).map_err(String::from)?;
    let adapter = OpenClawAdapter::new(install_dir);

    if let Some(mut process) = state.process.lock().expect("process lock poisoned").take() {
        let _ = adapter.stop();
        let _ = process.child.kill();
        let _ = process.child.wait();
        push_log(&state.logs, "system", "Service stopped".to_string());
    }

    let mut cfg = state.config.lock().expect("config lock poisoned");
    cfg.status = if cfg.installed_path.is_some() {
        OpenClawStatus::Installed
    } else {
        OpenClawStatus::NotInstalled
    };
    let app_dir = app_data_dir(&app).map_err(String::from)?;
    save_config(&app_dir, &cfg).map_err(String::from)?;
    Ok(())
}

#[tauri::command]
fn open_ui(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let cfg = state.config.lock().expect("config lock poisoned").clone();
    let install_dir = openclaw_install_dir(&app, &cfg).map_err(String::from)?;
    let adapter = OpenClawAdapter::new(install_dir);
    let url = adapter.ui_url(cfg.port);
    app.opener().open_url(&url, None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn detect_ollama_models() -> Result<Vec<String>, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client
        .get("http://127.0.0.1:11434/api/tags")
        .send()
        .map_err(|e| format!("Ollama not detected: {e}"))?;

    let json: serde_json::Value = response.json().map_err(|e| e.to_string())?;
    let models = json["models"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|m| m["name"].as_str().map(ToString::to_string))
        .collect();
    Ok(models)
}

#[tauri::command]
fn pull_ollama_model(model: String) -> Result<(), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|e| e.to_string())?;
    let payload = serde_json::json!({ "name": model });
    client
        .post("http://127.0.0.1:11434/api/pull")
        .json(&payload)
        .send()
        .map_err(|e| format!("Failed to pull Ollama model: {e}"))?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            fn boxed_err(msg: String) -> Box<dyn std::error::Error> {
                Box::new(std::io::Error::new(std::io::ErrorKind::Other, msg))
            }
            let app_handle = app.handle().clone();
            let app_dir = app_data_dir(&app_handle).map_err(|e| boxed_err(e.to_string()))?;
            ensure_app_dir(&app_dir).map_err(|e| boxed_err(e.to_string()))?;
            let cfg = load_config(&app_dir).map_err(|e| boxed_err(e.to_string()))?;
            app.manage(AppState::new(cfg));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            get_logs,
            install_openclaw,
            update_openclaw,
            save_model_config,
            start_service,
            stop_service,
            open_ui,
            detect_ollama_models,
            pull_ollama_model
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
