use crate::types::{AppConfig, LogLine, OperationProgress};
use std::collections::VecDeque;
use std::process::Child;
use std::sync::{Arc, Mutex};

pub struct ManagedProcess {
    pub child: Child,
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Mutex<AppConfig>>,
    pub logs: Arc<Mutex<VecDeque<LogLine>>>,
    pub process: Arc<Mutex<Option<ManagedProcess>>>,
    pub progress: Arc<Mutex<OperationProgress>>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config: Arc::new(Mutex::new(config)),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(500))),
            process: Arc::new(Mutex::new(None)),
            progress: Arc::new(Mutex::new(OperationProgress::default())),
        }
    }
}
