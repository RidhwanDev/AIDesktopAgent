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
use crate::types::{AppConfig, LogLine, ModelProvider, OpenClawStatus, OperationProgress};
use reqwest::blocking::Client;
use std::fs;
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

fn set_operation_progress_inner(
    app_state: &AppState,
    active: bool,
    operation: &str,
    percent: u8,
    step: &str,
    message: &str,
    error: Option<String>,
) {
    let mut progress = app_state.progress.lock().expect("progress lock poisoned");
    progress.active = active;
    progress.operation = operation.to_string();
    progress.percent = percent;
    progress.step = step.to_string();
    progress.message = message.to_string();
    progress.error = error;
}

fn set_operation_progress(
    state: &State<'_, AppState>,
    active: bool,
    operation: &str,
    percent: u8,
    step: &str,
    message: &str,
    error: Option<String>,
) {
    set_operation_progress_inner(state.inner(), active, operation, percent, step, message, error);
}

fn perform_install(app: AppHandle, app_state: AppState) {
    let result = (|| -> Result<(), String> {
        let cfg_snapshot = app_state.config.lock().expect("config lock poisoned").clone();
        let install_dir = openclaw_install_dir(&app, &cfg_snapshot).map_err(String::from)?;
        let adapter = OpenClawAdapter::new(install_dir.clone());
        let mut last_step = String::new();

        let steps = adapter
            .install_with_progress(|percent, step, message| {
                set_operation_progress_inner(&app_state, true, "install", percent, step, message, None);
                if step != last_step {
                    push_log(
                        &app_state.logs,
                        "system",
                        format!("[install:{step}] {message} ({percent}%)"),
                    );
                    last_step = step.to_string();
                }
            })
            .map_err(String::from)?;

        for step in &steps {
            let msg = format!("[install:{}] {}", step.step, step.message);
            push_log(&app_state.logs, "system", msg);
        }
        if let Some(failed) = steps.iter().find(|s| !s.ok) {
            return Err(format!("Install step '{}' failed: {}", failed.step, failed.message));
        }

        let mut cfg = app_state.config.lock().expect("config lock poisoned");
        cfg.installed_path = Some(install_dir.display().to_string());
        cfg.status = OpenClawStatus::Installed;
        cfg.last_error = None;

        let app_dir = app_data_dir(&app).map_err(String::from)?;
        ensure_app_dir(&app_dir).map_err(String::from)?;
        save_config(&app_dir, &cfg).map_err(String::from)?;

        set_operation_progress_inner(&app_state, false, "install", 100, "done", "Install complete", None);
        Ok(())
    })();

    if let Err(msg) = result {
        {
            let mut cfg = app_state.config.lock().expect("config lock poisoned");
            cfg.status = OpenClawStatus::Error;
            cfg.last_error = Some(msg.clone());
            if let Ok(app_dir) = app_data_dir(&app) {
                let _ = save_config(&app_dir, &cfg);
            }
        }
        push_log(&app_state.logs, "system", format!("Install failed: {msg}"));
        set_operation_progress_inner(
            &app_state,
            false,
            "install",
            100,
            "failed",
            "Install failed",
            Some(msg),
        );
    }
}

fn perform_update(app: AppHandle, app_state: AppState) {
    let result = (|| -> Result<(), String> {
        let cfg_snapshot = app_state.config.lock().expect("config lock poisoned").clone();
        let install_dir = openclaw_install_dir(&app, &cfg_snapshot).map_err(String::from)?;
        let adapter = OpenClawAdapter::new(install_dir);
        let mut last_step = String::new();

        let steps = adapter
            .update_with_progress(|percent, step, message| {
                set_operation_progress_inner(&app_state, true, "update", percent, step, message, None);
                if step != last_step {
                    push_log(
                        &app_state.logs,
                        "system",
                        format!("[update:{step}] {message} ({percent}%)"),
                    );
                    last_step = step.to_string();
                }
            })
            .map_err(String::from)?;

        for step in &steps {
            let msg = format!("[update:{}] {}", step.step, step.message);
            push_log(&app_state.logs, "system", msg);
        }
        if let Some(failed) = steps.iter().find(|s| !s.ok) {
            return Err(format!("Update step '{}' failed: {}", failed.step, failed.message));
        }

        let mut cfg = app_state.config.lock().expect("config lock poisoned");
        cfg.last_error = None;
        let app_dir = app_data_dir(&app).map_err(String::from)?;
        save_config(&app_dir, &cfg).map_err(String::from)?;

        set_operation_progress_inner(&app_state, false, "update", 100, "done", "Update complete", None);
        Ok(())
    })();

    if let Err(msg) = result {
        {
            let mut cfg = app_state.config.lock().expect("config lock poisoned");
            cfg.status = OpenClawStatus::Error;
            cfg.last_error = Some(msg.clone());
            if let Ok(app_dir) = app_data_dir(&app) {
                let _ = save_config(&app_dir, &cfg);
            }
        }
        push_log(&app_state.logs, "system", format!("Update failed: {msg}"));
        set_operation_progress_inner(
            &app_state,
            false,
            "update",
            100,
            "failed",
            "Update failed",
            Some(msg),
        );
    }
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
fn get_operation_progress(state: State<'_, AppState>) -> OperationProgress {
    state.progress.lock().expect("progress lock poisoned").clone()
}

#[tauri::command]
fn install_openclaw(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state
        .progress
        .lock()
        .expect("progress lock poisoned")
        .active
    {
        return Err("Another operation is already running.".to_string());
    }

    set_operation_progress(&state, true, "install", 0, "init", "Starting install", None);
    let app_state = state.inner().clone();
    std::thread::spawn(move || perform_install(app, app_state));
    Ok(())
}

#[tauri::command]
fn update_openclaw(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if state
        .progress
        .lock()
        .expect("progress lock poisoned")
        .active
    {
        return Err("Another operation is already running.".to_string());
    }

    set_operation_progress(&state, true, "update", 0, "init", "Starting update", None);
    let app_state = state.inner().clone();
    std::thread::spawn(move || perform_update(app, app_state));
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
fn reset_install(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    if let Some(mut process) = state.process.lock().expect("process lock poisoned").take() {
        let _ = process.child.kill();
        let _ = process.child.wait();
        push_log(&state.logs, "system", "Service stopped for reset".to_string());
    }

    let mut cfg = state.config.lock().expect("config lock poisoned");
    let install_dir = openclaw_install_dir(&app, &cfg).map_err(String::from)?;

    if install_dir.exists() {
        fs::remove_dir_all(&install_dir).map_err(|e| format!("Failed to remove install dir: {e}"))?;
        push_log(
            &state.logs,
            "system",
            format!("Removed install directory: {}", install_dir.display()),
        );
    }

    cfg.installed_path = None;
    cfg.status = OpenClawStatus::NotInstalled;
    cfg.last_error = None;

    let app_dir = app_data_dir(&app).map_err(String::from)?;
    save_config(&app_dir, &cfg).map_err(String::from)?;
    set_operation_progress(&state, false, "idle", 0, "", "", None);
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
            get_operation_progress,
            install_openclaw,
            update_openclaw,
            save_model_config,
            start_service,
            stop_service,
            reset_install,
            open_ui,
            detect_ollama_models,
            pull_ollama_model
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
