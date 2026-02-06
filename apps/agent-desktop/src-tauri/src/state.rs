use crate::types::{AppConfig, LogLine};
use std::collections::VecDeque;
use std::process::Child;
use std::sync::{Arc, Mutex};

pub struct ManagedProcess {
    pub child: Child,
}

pub struct AppState {
    pub config: Arc<Mutex<AppConfig>>,
    pub logs: Arc<Mutex<VecDeque<LogLine>>>,
    pub process: Arc<Mutex<Option<ManagedProcess>>>,
}

impl AppState {
    pub fn new(config: AppConfig) -> Self {
        Self {
            config: Arc::new(Mutex::new(config)),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(500))),
            process: Arc::new(Mutex::new(None)),
        }
    }
}
