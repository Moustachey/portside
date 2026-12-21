//! Thin, typed wrapper around the `ddev` CLI.
//!
//! Portside never edits DDEV internals: it calls the CLI (preferring its JSON
//! output) so projects stay 100% compatible with plain `ddev` usage.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::error::{AppError, AppResult};
use crate::process;
use crate::translate::{self, Explanation};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// One project as reported by `ddev list -j`. Unknown fields are ignored and
/// missing ones default, so newer/older DDEV versions don't break parsing.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub name: String,
    pub status: String,
    #[serde(rename = "status_desc")]
    pub status_desc: String,
    pub approot: String,
    pub shortroot: String,
    #[serde(rename = "type")]
    pub project_type: String,
    pub primary_url: String,
    pub httpsurl: String,
    pub httpurl: String,
    pub mailpit_https_url: String,
    pub mailpit_url: String,
}

#[derive(Deserialize)]
struct ListEnvelope {
    #[serde(default)]
    raw: Option<Vec<Project>>,
}

/// Parse the JSON envelope DDEV prints for `ddev list -j`.
///
/// DDEV may print several JSON lines (e.g. warnings); we take the one with
/// a `raw` array.
pub fn parse_list_output(stdout: &str) -> AppResult<Vec<Project>> {
    for line in stdout.lines().map(str::trim).filter(|l| l.starts_with('{')) {
        if let Ok(env) = serde_json::from_str::<ListEnvelope>(line) {
            if let Some(raw) = env.raw {
                return Ok(raw);
            }
        }
    }
    // No projects: DDEV prints a message without `raw`.
    if stdout.contains("No DDEV projects") || stdout.trim().is_empty() {
        return Ok(Vec::new());
    }
    Err(AppError::UnexpectedOutput(first_line(stdout)))
}

fn first_line(s: &str) -> String {
    s.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

pub async fn list(ddev: &Path) -> AppResult<Vec<Project>> {
    let out = process::capture(ddev, &["list", "-j"]).await?;
    if !out.success && out.stdout.trim().is_empty() {
        return Err(AppError::UnexpectedOutput(first_line(&out.stderr)));
    }
    parse_list_output(&out.stdout)
}

/// `ddev version -j` returns a map of component versions.
pub async fn version(ddev: &Path) -> AppResult<serde_json::Value> {
    let out = process::capture(ddev, &["version", "-j"]).await?;
    for line in out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with('{'))
    {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            if let Some(raw) = v.get("raw") {
                return Ok(raw.clone());
            }
        }
    }
    Err(AppError::UnexpectedOutput(first_line(&out.stdout)))
}

/// Lifecycle actions Portside can run. A closed list: the UI can't ask the
/// backend to run arbitrary commands.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Action {
    Start,
    Stop,
    Restart,
    StartAll,
    StopAll,
    Poweroff,
}

impl Action {
    pub fn needs_project(self) -> bool {
        matches!(self, Action::Start | Action::Stop | Action::Restart)
    }

    /// Arguments for `ddev`, for the given project (if any).
    pub fn args(self, project: Option<&str>) -> AppResult<Vec<String>> {
        let mut args: Vec<String> = match self {
            Action::Start => vec!["start".into()],
            Action::Stop => vec!["stop".into()],
            Action::Restart => vec!["restart".into()],
            Action::StartAll => vec!["start".into(), "--all".into()],
            Action::StopAll => vec!["stop".into(), "--all".into()],
            Action::Poweroff => vec!["poweroff".into()],
        };
        if self.needs_project() {
            let name = project.ok_or_else(|| AppError::InvalidProjectName(String::new()))?;
            validate_project_name(name)?;
            args.push(name.to_string());
        }
        Ok(args)
    }
}

/// DDEV project names are hostname-safe: letters, digits, hyphens.
/// We also allow dots/underscores to be lenient, but nothing a shell or the
/// CLI could interpret as an option.
pub fn validate_project_name(name: &str) -> AppResult<()> {
    let ok = !name.is_empty()
        && name.len() <= 100
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(AppError::InvalidProjectName(name.to_string()))
    }
}

/// The equivalent terminal command, for "Copy as DDEV command".
pub fn command_preview(args: &[String]) -> String {
    format!("ddev {}", args.join(" "))
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobStarted {
    pub job_id: u64,
    pub command: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobOutput {
    job_id: u64,
    stream: &'static str,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobFinished {
    job_id: u64,
    success: bool,
    code: Option<i32>,
    /// Plain-English reason, only when the job failed.
    explanation: Option<Explanation>,
}

/// Keep the last lines of a job's output so a failure can be explained.
const KEEP_LINES: usize = 300;

fn remember(log: &Mutex<VecDeque<String>>, line: &str) {
    if let Ok(mut l) = log.lock() {
        if l.len() == KEEP_LINES {
            l.pop_front();
        }
        l.push_back(line.to_string());
    }
}

pub const EVENT_JOB_OUTPUT: &str = "job://output";
pub const EVENT_JOB_FINISHED: &str = "job://finished";

static NEXT_JOB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Start a long-running `ddev` command. Output is streamed to the UI as
/// events; returns immediately with a job id.
pub fn spawn_job(app: &AppHandle, ddev: PathBuf, args: Vec<String>) -> AppResult<JobStarted> {
    let job_id = NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let command = command_preview(&args);
    let mut child = process::command(&ddev)
        .args(&args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null())
        .spawn()?;

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app = app.clone();
    let log = Arc::new(Mutex::new(VecDeque::new()));

    tauri::async_runtime::spawn(async move {
        let a1 = app.clone();
        let log1 = log.clone();
        let log2 = log.clone();
        let out_task = async move {
            if let Some(out) = stdout {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    remember(&log1, &line);
                    let _ = a1.emit(
                        EVENT_JOB_OUTPUT,
                        JobOutput {
                            job_id,
                            stream: "stdout",
                            line,
                        },
                    );
                }
            }
        };
        let a2 = app.clone();
        let err_task = async move {
            if let Some(err) = stderr {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    remember(&log2, &line);
                    let _ = a2.emit(
                        EVENT_JOB_OUTPUT,
                        JobOutput {
                            job_id,
                            stream: "stderr",
                            line,
                        },
                    );
                }
            }
        };
        tokio::join!(out_task, err_task);
        let status = child.wait().await;
        let (success, code) = match status {
            Ok(s) => (s.success(), s.code()),
            Err(_) => (false, None),
        };
        let explanation = if success {
            None
        } else {
            let text = log
                .lock()
                .map(|l| l.iter().cloned().collect::<Vec<_>>().join("\n"))
                .unwrap_or_default();
            Some(translate::explain(&text).unwrap_or_else(|| translate::fallback(&text)))
        };
        let _ = app.emit(
            EVENT_JOB_FINISHED,
            JobFinished {
                job_id,
                success,
                code,
                explanation,
            },
        );
    });

    Ok(JobStarted { job_id, command })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"level":"info","msg":"listing","raw":[{"approot":"/Users/me/Sites/demo","docroot":"","httpsurl":"https://demo.ddev.site","httpurl":"http://demo.ddev.site","mailpit_https_url":"https://demo.ddev.site:8026","mailpit_url":"http://demo.ddev.site:8025","mutagen_enabled":false,"name":"demo","nodejs_version":"22","primary_url":"https://demo.ddev.site","router":"traefik","router_disabled":false,"shortroot":"~/Sites/demo","status":"running","status_desc":"running","type":"wordpress","some_future_field":123}],"time":"2026-12-21T10:00:00Z"}"#;

    #[test]
    fn parses_ddev_list_json() {
        let projects = parse_list_output(SAMPLE).unwrap();
        assert_eq!(projects.len(), 1);
        let p = &projects[0];
        assert_eq!(p.name, "demo");
        assert_eq!(p.status, "running");
        assert_eq!(p.project_type, "wordpress");
        assert_eq!(p.primary_url, "https://demo.ddev.site");
    }

    #[test]
    fn tolerates_warning_lines_before_json() {
        let out = format!("{{\"level\":\"warning\",\"msg\":\"something\"}}\n{SAMPLE}");
        assert_eq!(parse_list_output(&out).unwrap().len(), 1);
    }

    #[test]
    fn empty_list_is_ok() {
        assert!(parse_list_output("").unwrap().is_empty());
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(parse_list_output("panic: something broke").is_err());
    }

    #[test]
    fn project_names_are_validated() {
        assert!(validate_project_name("my-site").is_ok());
        assert!(validate_project_name("my_site.v2").is_ok());
        assert!(validate_project_name("--all").is_err());
        assert!(validate_project_name("a b").is_err());
        assert!(validate_project_name("x;rm").is_err());
        assert!(validate_project_name("").is_err());
    }

    #[test]
    fn action_args_and_preview() {
        let args = Action::Start.args(Some("demo")).unwrap();
        assert_eq!(command_preview(&args), "ddev start demo");
        assert_eq!(
            command_preview(&Action::Poweroff.args(None).unwrap()),
            "ddev poweroff"
        );
        assert!(Action::Stop.args(None).is_err());
    }
}
