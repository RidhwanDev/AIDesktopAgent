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
const NODE_VERSION: &str = "22.12.0";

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

#[derive(Clone)]
struct NodeRuntime {
    node_cmd: String,
    npm_cmd: String,
}

impl OpenClawAdapter {
    pub fn new(install_dir: PathBuf) -> Self {
        Self { install_dir }
    }

    fn ensure_layout(&self) -> Result<(), AppError> {
        fs::create_dir_all(&self.install_dir)?;
        Ok(())
    }

    fn runtime_dir(&self) -> PathBuf {
        self.install_dir.join(".runtime")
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
        let output = Command::new(cmd)
            .args(args)
            .current_dir(cwd)
            .env("npm_config_optional", "false")
            .env("PNPM_IGNORE_OPTIONAL", "true")
            .output()?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let summary = stderr
                .lines()
                .rev()
                .take(6)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join(" | ");
            Err(AppError::Msg(format!(
                "Command failed: {cmd}. {}",
                if summary.is_empty() {
                    "No stderr output captured".to_string()
                } else {
                    summary
                }
            )))
        }
    }

    fn command_exists(&self, cmd: &str) -> bool {
        let checker = if cfg!(target_os = "windows") {
            "where"
        } else {
            "which"
        };
        Command::new(checker)
            .arg(cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn command_output(&self, cmd: &str, args: &[&str]) -> Option<String> {
        Command::new(cmd).args(args).output().ok().and_then(|out| {
            if out.status.success() {
                Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
            } else {
                None
            }
        })
    }

    fn parse_semver_triplet(version: &str) -> Option<(u32, u32, u32)> {
        let clean = version.trim().trim_start_matches('v');
        let mut parts = clean.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;
        let patch = parts.next()?.parse::<u32>().ok()?;
        Some((major, minor, patch))
    }

    fn node_version_supported(version: &str) -> bool {
        Self::parse_semver_triplet(version)
            .map(|(major, minor, patch)| {
                major > 22 || (major == 22 && (minor > 12 || (minor == 12 && patch >= 0)))
            })
            .unwrap_or(false)
    }

    fn machine_arch(&self) -> String {
        if cfg!(target_os = "windows") {
            self.command_output("cmd", &["/C", "echo", "%PROCESSOR_ARCHITECTURE%"])
                .unwrap_or_else(|| "unknown".to_string())
                .to_lowercase()
        } else {
            self.command_output("uname", &["-m"])
                .unwrap_or_else(|| "unknown".to_string())
                .to_lowercase()
        }
    }

    fn nodejs_arch_label(&self) -> &'static str {
        let arch = self.machine_arch();
        if arch.contains("arm64") || arch.contains("aarch64") {
            "arm64"
        } else {
            "x64"
        }
    }

    fn node_dist_filename(&self) -> String {
        let arch = self.nodejs_arch_label();
        if cfg!(target_os = "windows") {
            format!("node-v{NODE_VERSION}-win-{arch}.zip")
        } else if cfg!(target_os = "macos") {
            format!("node-v{NODE_VERSION}-darwin-{arch}.tar.gz")
        } else {
            format!("node-v{NODE_VERSION}-linux-{arch}.tar.gz")
        }
    }

    fn node_dist_url(&self) -> String {
        format!(
            "https://nodejs.org/dist/v{NODE_VERSION}/{}",
            self.node_dist_filename()
        )
    }

    fn extract_node_archive(&self, archive: &[u8]) -> Result<PathBuf, AppError> {
        let runtime_dir = self.runtime_dir();
        fs::create_dir_all(&runtime_dir)?;

        if cfg!(target_os = "windows") {
            let mut zip = ZipArchive::new(Cursor::new(archive.to_vec()))
                .map_err(|e| AppError::Msg(format!("node zip parse failed: {e}")))?;
            for i in 0..zip.len() {
                let mut file = zip
                    .by_index(i)
                    .map_err(|e| AppError::Msg(format!("node zip entry failed: {e}")))?;
                let outpath = match file.enclosed_name() {
                    Some(path) => runtime_dir.join(path),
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
        } else {
            let decoder = flate2::read::GzDecoder::new(Cursor::new(archive.to_vec()));
            let mut tar = tar::Archive::new(decoder);
            tar.unpack(&runtime_dir)
                .map_err(|e| AppError::Msg(format!("node tar unpack failed: {e}")))?;
        }

        self.find_portable_node_root()
            .ok_or_else(|| AppError::Msg("Portable Node extracted but runtime root not found".to_string()))
    }

    fn find_portable_node_root(&self) -> Option<PathBuf> {
        let runtime_dir = self.runtime_dir();
        if !runtime_dir.exists() {
            return None;
        }

        let needle = format!("node-v{NODE_VERSION}");
        fs::read_dir(runtime_dir)
            .ok()?
            .filter_map(Result::ok)
            .find_map(|entry| {
                let path = entry.path();
                if path.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with(&needle) {
                        return Some(path);
                    }
                }
                None
            })
    }

    fn portable_runtime(&self) -> Option<NodeRuntime> {
        let root = self.find_portable_node_root()?;
        if cfg!(target_os = "windows") {
            let node = root.join("node.exe");
            let npm = root.join("npm.cmd");
            if node.exists() && npm.exists() {
                return Some(NodeRuntime {
                    node_cmd: node.display().to_string(),
                    npm_cmd: npm.display().to_string(),
                });
            }
        } else {
            let node = root.join("bin").join("node");
            let npm = root.join("bin").join("npm");
            if node.exists() && npm.exists() {
                return Some(NodeRuntime {
                    node_cmd: node.display().to_string(),
                    npm_cmd: npm.display().to_string(),
                });
            }
        }
        None
    }

    fn system_runtime_if_supported(&self) -> Option<NodeRuntime> {
        if !self.command_exists("node") || !self.command_exists("npm") {
            return None;
        }
        let version = self.command_output("node", &["-p", "process.versions.node"])?;
        if !Self::node_version_supported(&version) {
            return None;
        }

        let machine = self.machine_arch();
        let node_arch = self
            .command_output("node", &["-p", "process.arch"])
            .unwrap_or_else(|| "unknown".to_string());
        if machine.contains("arm") && node_arch == "x64" {
            return None;
        }

        Some(NodeRuntime {
            node_cmd: "node".to_string(),
            npm_cmd: "npm".to_string(),
        })
    }

    fn ensure_node_runtime_with_progress<F>(&self, mut progress: F) -> Result<NodeRuntime, AppError>
    where
        F: FnMut(u8, &str),
    {
        if let Some(runtime) = self.portable_runtime() {
            return Ok(runtime);
        }
        if let Some(runtime) = self.system_runtime_if_supported() {
            return Ok(runtime);
        }

        progress(22, "Downloading portable Node.js runtime");
        let client = Client::builder().timeout(Duration::from_secs(180)).build()?;
        let bytes = client.get(self.node_dist_url()).send()?.bytes()?;

        progress(35, "Extracting portable Node.js runtime");
        self.extract_node_archive(bytes.as_ref())?;

        self.portable_runtime().ok_or_else(|| {
            AppError::Msg(
                "Failed to initialize portable Node runtime. Install Node 22.12+ manually and retry."
                    .to_string(),
            )
        })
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

    fn install_deps_with_runtime(&self, runtime: &NodeRuntime) -> Result<bool, AppError> {
        let base_args = vec![
            "install".to_string(),
            "--omit=dev".to_string(),
            "--omit=optional".to_string(),
            "--no-audit".to_string(),
            "--no-fund".to_string(),
        ];

        let first_try = self.run_command(
            &runtime.npm_cmd,
            base_args.clone(),
            &self.install_dir,
        );
        if first_try.is_ok() {
            return Ok(false);
        }

        // Fallback for repos with failing native postinstall scripts (e.g. node-llama-cpp).
        let mut fallback_args = base_args;
        fallback_args.push("--ignore-scripts".to_string());
        self.run_command(&runtime.npm_cmd, fallback_args, &self.install_dir)?;
        Ok(true)
    }

    pub fn install_with_progress<F>(&self, mut progress: F) -> Result<Vec<InstallStepResult>, AppError>
    where
        F: FnMut(u8, &str, &str),
    {
        progress(5, "choose_install_directory", "Preparing install directory");
        self.ensure_layout()?;

        let mut steps = vec![InstallStepResult {
            step: "choose_install_directory".to_string(),
            ok: true,
            message: self.install_dir.display().to_string(),
        }];

        progress(15, "download_source", "Downloading OpenClaw source");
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

        progress(20, "dependency_checks", "Checking Node runtime");
        let runtime = match self.ensure_node_runtime_with_progress(|p, m| {
            progress(p, "install_node_runtime", m)
        }) {
            Ok(runtime) => runtime,
            Err(err) => {
                steps.push(InstallStepResult {
                    step: "dependency_checks".to_string(),
                    ok: false,
                    message: err.to_string(),
                });
                progress(100, "dependency_checks", "Node runtime setup failed");
                return Ok(steps);
            }
        };

        if !self.install_dir.join("package.json").exists() {
            steps.push(InstallStepResult {
                step: "dependency_checks".to_string(),
                ok: false,
                message: "No package.json found in source; verify OpenClaw repository layout."
                    .to_string(),
            });
            progress(100, "dependency_checks", "Repository layout missing package.json");
            return Ok(steps);
        }

        steps.push(InstallStepResult {
            step: "dependency_checks".to_string(),
            ok: true,
            message: "Runtime check passed".to_string(),
        });

        progress(70, "install_dependencies", "Installing dependencies");
        let scripts_skipped = self.install_deps_with_runtime(&runtime)?;
        steps.push(InstallStepResult {
            step: "install_dependencies".to_string(),
            ok: true,
            message: if scripts_skipped {
                format!(
                    "Dependencies installed with {} (fallback: --ignore-scripts enabled)",
                    runtime.npm_cmd
                )
            } else {
                format!("Dependencies installed with {}", runtime.npm_cmd)
            },
        });

        progress(100, "done", "Install finished");
        Ok(steps)
    }

    pub fn update_with_progress<F>(&self, mut progress: F) -> Result<Vec<InstallStepResult>, AppError>
    where
        F: FnMut(u8, &str, &str),
    {
        if !Path::new(&self.install_dir).exists() {
            return Err(AppError::Msg(
                "Cannot update before install. Install OpenClaw first.".to_string(),
            ));
        }

        progress(20, "install_node_runtime", "Checking Node runtime");
        let runtime = self.ensure_node_runtime_with_progress(|p, m| {
            progress(p, "install_node_runtime", m)
        })?;

        progress(35, "update_source", "Fetching latest OpenClaw source");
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

        progress(70, "install_dependencies", "Refreshing dependencies");
        let scripts_skipped = self.install_deps_with_runtime(&runtime)?;
        steps.push(InstallStepResult {
            step: "install_dependencies".to_string(),
            ok: true,
            message: if scripts_skipped {
                format!(
                    "Dependencies refreshed with {} (fallback: --ignore-scripts enabled)",
                    runtime.npm_cmd
                )
            } else {
                format!("Dependencies refreshed with {}", runtime.npm_cmd)
            },
        });

        progress(100, "done", "Update finished");
        Ok(steps)
    }
}

impl EngineAdapter for OpenClawAdapter {
    fn install(&self) -> Result<Vec<InstallStepResult>, AppError> {
        self.install_with_progress(|_, _, _| {})
    }

    fn update(&self) -> Result<Vec<InstallStepResult>, AppError> {
        self.update_with_progress(|_, _, _| {})
    }

    fn start(&self, port: u16) -> Result<(String, Vec<String>), AppError> {
        let script = self.create_dummy_server_script()?;
        let node_cmd = if let Some(runtime) = self.portable_runtime() {
            runtime.node_cmd
        } else {
            "node".to_string()
        };
        Ok((node_cmd, vec![script.display().to_string(), port.to_string()]))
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
