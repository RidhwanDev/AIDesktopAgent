use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OpenClawStatus {
    NotInstalled,
    Installed,
    Running,
    Error,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelProvider {
    Openai,
    Anthropic,
    Ollama,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub installed_path: Option<String>,
    pub status: OpenClawStatus,
    pub selected_model_provider: ModelProvider,
    pub selected_model: String,
    pub api_key_ref: Option<String>,
    pub port: u16,
    pub last_error: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            installed_path: None,
            status: OpenClawStatus::NotInstalled,
            selected_model_provider: ModelProvider::Openai,
            selected_model: "gpt-4o-mini".to_string(),
            api_key_ref: None,
            port: 3789,
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub ts: String,
    pub source: String,
    pub line: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallStepResult {
    pub step: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationProgress {
    pub active: bool,
    pub operation: String,
    pub percent: u8,
    pub step: String,
    pub message: String,
    pub error: Option<String>,
}

impl Default for OperationProgress {
    fn default() -> Self {
        Self {
            active: false,
            operation: "idle".to_string(),
            percent: 0,
            step: String::new(),
            message: String::new(),
            error: None,
        }
    }
}
