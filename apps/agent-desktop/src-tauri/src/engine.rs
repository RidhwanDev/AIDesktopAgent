use crate::error::AppError;
use crate::types::{AppConfig, InstallStepResult, ModelProvider};
use reqwest::blocking::Client;
use std::ffi::OsStr;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use zip::ZipArchive;

const DEFAULT_REPO_URL: &str = "https://github.com/openclaw/openclaw.git";
const DEFAULT_ZIP_URL: &str = "https://github.com/openclaw/openclaw/archive/refs/heads/main.zip";

pub trait EngineAdapter {
    fn install(&self) -> Result<Vec<InstallStepResult>, AppError>;
    fn update(&self) -> Result<Vec<InstallStepResult>, AppError>;
    fn start(&self, port: u16) -> Result<(String, Vec<String>), AppError>;
    fn stop(&self) -> Result<(), AppError>;
    fn write_config(&self, config: &AppConfig, api_key: Option<String>) -> Result<(), AppError>;
    fn detect_health(&self, port: u16) -> Result<bool, AppError>;
    fn ui_url(&self, port: u16) -> String;
}

#[derive(Clone)]
pub struct OpenClawAdapter {
    pub install_dir: PathBuf,
}

impl OpenClawAdapter {
    pub fn new(install_dir: PathBuf) -> Self {
        Self { install_dir }
    }

    fn ensure_layout(&self) -> Result<(), AppError> {
        fs::create_dir_all(&self.install_dir)?;
        Ok(())
    }

    fn env_path(&self) -> PathBuf {
        self.install_dir.join(".env")
    }

    fn source_ready(&self) -> bool {
        self.install_dir.join("package.json").exists() || self.install_dir.join(".git").exists()
    }

    fn build_env(config: &AppConfig, api_key: Option<String>) -> String {
        let provider = match config.selected_model_provider {
            ModelProvider::Openai => "openai",
            ModelProvider::Anthropic => "anthropic",
            ModelProvider::Ollama => "ollama",
        };

        let mut lines = vec![
            format!("OPENCLAW_PROVIDER={provider}"),
            format!("OPENCLAW_MODEL={}", config.selected_model),
            format!("OPENCLAW_PORT={}", config.port),
        ];

        if let Some(key) = api_key {
            lines.push(format!("OPENCLAW_API_KEY={key}"));
        }

        lines.join("\n") + "\n"
    }

    fn create_dummy_server_script(&self) -> Result<PathBuf, AppError> {
        let script = self.install_dir.join("dummy-server.js");
        if !script.exists() {
            fs::write(&script, include_str!("dummy-server.js"))?;
        }
        Ok(script)
    }

    fn run_command<I, S>(&self, cmd: &str, args: I, cwd: &Path) -> Result<(), AppError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let status = Command::new(cmd).args(args).current_dir(cwd).status()?;
        if status.success() {
            Ok(())
        } else {
            Err(AppError::Msg(format!("Command failed: {cmd}")))
        }
    }

    fn command_exists(&self, cmd: &str) -> bool {
        let checker = if cfg!(target_os = "windows") { "where" } else { "which" };
        Command::new(checker)
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn try_git_clone(&self) -> Result<(), AppError> {
        if !self.command_exists("git") {
            return Err(AppError::Msg("git not found".to_string()));
        }
        self.run_command(
            "git",
            vec![
                "clone".to_string(),
                "--depth".to_string(),
                "1".to_string(),
                DEFAULT_REPO_URL.to_string(),
                self.install_dir.display().to_string(),
            ],
            Path::new("."),
        )
    }

    fn try_zip_download(&self) -> Result<(), AppError> {
        let client = Client::builder().timeout(Duration::from_secs(60)).build()?;
        let bytes = client.get(DEFAULT_ZIP_URL).send()?.bytes()?;
        let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec()))
            .map_err(|e| AppError::Msg(format!("zip parse failed: {e}")))?;

        let tmp_extract = self.install_dir.join(".extract_tmp");
        if tmp_extract.exists() {
            fs::remove_dir_all(&tmp_extract)?;
        }
        fs::create_dir_all(&tmp_extract)?;

        for i in 0..archive.len() {
            let mut file = archive
                .by_index(i)
                .map_err(|e| AppError::Msg(format!("zip entry failed: {e}")))?;
            let outpath = match file.enclosed_name() {
                Some(path) => tmp_extract.join(path),
                None => continue,
            };

            if file.is_dir() {
                fs::create_dir_all(&outpath)?;
                continue;
            }

            if let Some(parent) = outpath.parent() {
                fs::create_dir_all(parent)?;
            }

            let mut outfile = fs::File::create(&outpath)?;
            std::io::copy(&mut file, &mut outfile)?;
        }

        let mut copied = false;
        for entry in fs::read_dir(&tmp_extract)? {
            let entry = entry?;
            if entry.path().is_dir() {
                for src in fs::read_dir(entry.path())? {
                    let src = src?;
                    let dest = self.install_dir.join(src.file_name());
                    if dest.exists() {
                        continue;
                    }
                    fs::rename(src.path(), dest)?;
                }
                copied = true;
                break;
            }
        }

        fs::remove_dir_all(&tmp_extract)?;

        if copied {
            Ok(())
        } else {
            Err(AppError::Msg(
                "zip extraction completed but no source directory found".to_string(),
            ))
        }
    }

    fn detect_install_cmd(&self) -> Option<(&'static str, Vec<&'static str>)> {
        if self.install_dir.join("pnpm-lock.yaml").exists() && self.command_exists("pnpm") {
            return Some(("pnpm", vec!["install", "--prod"]));
        }
        if self.install_dir.join("yarn.lock").exists() && self.command_exists("yarn") {
            return Some(("yarn", vec!["install", "--production=true"]));
        }
        if self.command_exists("npm") {
            return Some(("npm", vec!["install", "--omit=dev"]));
        }
        None
    }

    fn detect_update_cmd(&self) -> Option<(&'static str, Vec<&'static str>)> {
        if self.install_dir.join("pnpm-lock.yaml").exists() && self.command_exists("pnpm") {
            return Some(("pnpm", vec!["install", "--prod"]));
        }
        if self.install_dir.join("yarn.lock").exists() && self.command_exists("yarn") {
            return Some(("yarn", vec!["install", "--production=true"]));
        }
        if self.command_exists("npm") {
            return Some(("npm", vec!["install", "--omit=dev"]));
        }
        None
    }
}

impl EngineAdapter for OpenClawAdapter {
    fn install(&self) -> Result<Vec<InstallStepResult>, AppError> {
        self.ensure_layout()?;

        let mut steps = vec![InstallStepResult {
            step: "choose_install_directory".to_string(),
            ok: true,
            message: self.install_dir.display().to_string(),
        }];

        if !self.source_ready() {
            match self.try_git_clone() {
                Ok(_) => steps.push(InstallStepResult {
                    step: "download_source".to_string(),
                    ok: true,
                    message: "Downloaded source via git clone".to_string(),
                }),
                Err(git_err) => match self.try_zip_download() {
                    Ok(_) => steps.push(InstallStepResult {
                        step: "download_source".to_string(),
                        ok: true,
                        message: format!(
                            "Git unavailable ({git_err}); downloaded source via release zip"
                        ),
                    }),
                    Err(zip_err) => {
                        return Err(AppError::Msg(format!(
                            "Failed to download source by git or zip: {zip_err}"
                        )))
                    }
                },
            }
        } else {
            steps.push(InstallStepResult {
                step: "download_source".to_string(),
                ok: true,
                message: "Source already present in install directory".to_string(),
            });
        }

        if !self.command_exists("node") {
            steps.push(InstallStepResult {
                step: "dependency_checks".to_string(),
                ok: false,
                message: "Node.js is missing. Install Node.js 18+ and retry.".to_string(),
            });
            return Ok(steps);
        }

        if !self.install_dir.join("package.json").exists() {
            steps.push(InstallStepResult {
                step: "dependency_checks".to_string(),
                ok: false,
                message: "No package.json found in source; verify OpenClaw repository layout."
                    .to_string(),
            });
            return Ok(steps);
        }

        steps.push(InstallStepResult {
            step: "dependency_checks".to_string(),
            ok: true,
            message: "Runtime check passed".to_string(),
        });

        if let Some((cmd, args)) = self.detect_install_cmd() {
            self.run_command(cmd, args, &self.install_dir)?;
            steps.push(InstallStepResult {
                step: "install_dependencies".to_string(),
                ok: true,
                message: format!("Dependencies installed with {cmd}"),
            });
        } else {
            steps.push(InstallStepResult {
                step: "install_dependencies".to_string(),
                ok: false,
                message: "No supported package manager found (npm/pnpm/yarn).".to_string(),
            });
        }

        Ok(steps)
    }

    fn update(&self) -> Result<Vec<InstallStepResult>, AppError> {
        if !Path::new(&self.install_dir).exists() {
            return Err(AppError::Msg(
                "Cannot update before install. Install OpenClaw first.".to_string(),
            ));
        }

        let mut steps = Vec::new();
        if self.install_dir.join(".git").exists() && self.command_exists("git") {
            self.run_command("git", vec!["pull", "--ff-only"], &self.install_dir)?;
            steps.push(InstallStepResult {
                step: "update_source".to_string(),
                ok: true,
                message: "Updated source with git pull".to_string(),
            });
        } else {
            steps.push(InstallStepResult {
                step: "update_source".to_string(),
                ok: false,
                message: "Git metadata not found; reinstall is recommended for updates.".to_string(),
            });
        }

        if let Some((cmd, args)) = self.detect_update_cmd() {
            self.run_command(cmd, args, &self.install_dir)?;
            steps.push(InstallStepResult {
                step: "install_dependencies".to_string(),
                ok: true,
                message: format!("Dependencies refreshed with {cmd}"),
            });
        }

        Ok(steps)
    }

    fn start(&self, port: u16) -> Result<(String, Vec<String>), AppError> {
        let script = self.create_dummy_server_script()?;
        Ok((
            "node".to_string(),
            vec![script.display().to_string(), port.to_string()],
        ))
    }

    fn stop(&self) -> Result<(), AppError> {
        Ok(())
    }

    fn write_config(&self, config: &AppConfig, api_key: Option<String>) -> Result<(), AppError> {
        self.ensure_layout()?;
        fs::write(self.env_path(), Self::build_env(config, api_key))?;
        Ok(())
    }

    fn detect_health(&self, port: u16) -> Result<bool, AppError> {
        let url = format!("http://127.0.0.1:{port}/health");
        let ok = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(2))
            .build()?
            .get(url)
            .send()
            .map(|r| r.status().is_success())
            .unwrap_or(false);
        Ok(ok)
    }

    fn ui_url(&self, port: u16) -> String {
        format!("http://127.0.0.1:{port}")
    }
}
