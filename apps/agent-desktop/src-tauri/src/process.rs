use crate::error::AppError;
use crate::types::LogLine;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn spawn_with_logs(cmd: &str, args: &[String], logs: Arc<Mutex<VecDeque<LogLine>>>) -> Result<Child, AppError> {
    let mut child = Command::new(cmd)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;

    push_log(&logs, "system", format!("Starting process: {cmd} {}", args.join(" ")));

    if let Some(stdout) = child.stdout.take() {
        let logs_copy = logs.clone();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().flatten() {
                push_log(&logs_copy, "stdout", line);
            }
        });
    }

    if let Some(stderr) = child.stderr.take() {
        let logs_copy = logs.clone();
        thread::spawn(move || {
            let reader = BufReader::new(stderr);
            for line in reader.lines().flatten() {
                push_log(&logs_copy, "stderr", line);
            }
        });
    }

    Ok(child)
}

pub fn push_log(logs: &Arc<Mutex<VecDeque<LogLine>>>, source: &str, line: String) {
    let mut guard = logs.lock().expect("logs lock poisoned");
    while guard.len() >= 500 {
        guard.pop_front();
    }
    guard.push_back(LogLine {
        ts: now_iso_like(),
        source: source.to_string(),
        line,
    });
}

fn now_iso_like() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    secs.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_process_smoke() {
        let logs = Arc::new(Mutex::new(VecDeque::new()));
        let cmd = if cfg!(target_os = "windows") { "cmd" } else { "sh" };
        let args = if cfg!(target_os = "windows") {
            vec!["/C".to_string(), "echo smoke".to_string()]
        } else {
            vec!["-c".to_string(), "echo smoke".to_string()]
        };

        let mut child = spawn_with_logs(cmd, &args, logs).expect("should spawn process");
        let status = child.wait().expect("wait should work");
        assert!(status.success());
    }
}
