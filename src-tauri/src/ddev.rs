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

pub fn first_line(s: &str) -> String {
    s.lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(200)
        .collect()
}

pub async fn list(ddev: &Path) -> AppResult<Vec<Project>> {
    let out = process::capture_ddev(ddev, &["list", "-j"]).await?;
    if !out.success && out.stdout.trim().is_empty() {
        log::warn!("ddev list failed: {}", out.stderr.trim());
        return Err(AppError::UnexpectedOutput(first_line(&out.stderr)));
    }
    let mut projects = parse_list_output(&out.stdout).inspect_err(|e| {
        log::warn!(
            "ddev list output not understood ({e}): {}",
            out.stdout.trim()
        );
    })?;
    if crate::wsl::is_wsl_ddev(ddev) {
        // Paths inside Portside's WSL system, as Windows sees them.
        for p in &mut projects {
            p.approot = crate::wsl::to_windows(&p.approot).display().to_string();
            // Show the folder the way Windows shows it, not /mnt/c/...
            p.shortroot = p.approot.clone();
        }
    }
    Ok(projects)
}

/// `ddev version -j` returns a map of component versions.
pub async fn version(ddev: &Path) -> AppResult<serde_json::Value> {
    let out = process::capture_ddev(ddev, &["version", "-j"]).await?;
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
    /// The person pressed Cancel.
    cancelled: bool,
}

/// Cancel switches for running jobs.
fn cancels() -> &'static Mutex<std::collections::HashMap<u64, Arc<tokio::sync::Notify>>> {
    static MAP: std::sync::OnceLock<
        Mutex<std::collections::HashMap<u64, Arc<tokio::sync::Notify>>>,
    > = std::sync::OnceLock::new();
    MAP.get_or_init(Default::default)
}

/// Stop a running job: its current command is ended and later steps skipped.
pub fn cancel_job(job_id: u64) -> bool {
    let n = cancels().lock().ok().and_then(|m| m.get(&job_id).cloned());
    match n {
        Some(n) => {
            log::info!("job {job_id} cancel requested");
            n.notify_one();
            true
        }
        None => false,
    }
}

/// Keep the last lines of a job's output so a failure can be explained.
const KEEP_LINES: usize = 300;

fn remember(log: &Mutex<VecDeque<String>>, line: &str) {
    log::debug!("ddev> {line}");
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

/// One `ddev` command in a job, run in `cwd` when given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub args: Vec<String>,
    pub cwd: Option<PathBuf>,
    /// A path (relative to `cwd`) that exists once this step has done its
    /// work. Lets an interrupted setup resume without repeating it.
    pub done_marker: Option<String>,
}

impl Step {
    pub fn new(args: &[&str]) -> Self {
        Self {
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: None,
            done_marker: None,
        }
    }
    pub fn in_dir(mut self, dir: &Path) -> Self {
        self.cwd = Some(dir.to_path_buf());
        self
    }
    pub fn done_when(mut self, marker: &str) -> Self {
        self.done_marker = Some(marker.to_string());
        self
    }
}

/// Start a long-running `ddev` command. Output is streamed to the UI as
/// events; returns immediately with a job id.
pub fn spawn_job(app: &AppHandle, ddev: PathBuf, args: Vec<String>) -> AppResult<JobStarted> {
    let command = command_preview(&args);
    spawn_steps(
        app,
        ddev,
        vec![Step {
            args,
            cwd: None,
            done_marker: None,
        }],
        command,
    )
}

/// Run `steps` one after another as a single job, stopping at the first
/// failure. `command` is what "Copy as DDEV command" shows.
pub fn spawn_steps(
    app: &AppHandle,
    ddev: PathBuf,
    steps: Vec<Step>,
    command: String,
) -> AppResult<JobStarted> {
    spawn_steps_then(app, ddev, steps, command, || {})
}

/// Like `spawn_steps`, then runs `on_success` once every step has worked
/// (before the job is reported as finished).
pub fn spawn_steps_then(
    app: &AppHandle,
    ddev: PathBuf,
    steps: Vec<Step>,
    command: String,
    on_success: impl FnOnce() + Send + 'static,
) -> AppResult<JobStarted> {
    let job_id = NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    log::info!("job {job_id} started: {command}");
    let app = app.clone();
    let log = Arc::new(Mutex::new(VecDeque::new()));

    let cancel = Arc::new(tokio::sync::Notify::new());
    if let Ok(mut m) = cancels().lock() {
        m.insert(job_id, cancel.clone());
    }

    tauri::async_runtime::spawn(async move {
        let mut result = (true, Some(0));
        let mut cancelled = false;
        for step in steps {
            let (ok, code, was_cancelled) =
                run_step(&app, job_id, &ddev, &step, &log, &cancel).await;
            result = (ok, code);
            if was_cancelled {
                cancelled = true;
                break;
            }
            if !ok {
                break;
            }
        }
        if let Ok(mut m) = cancels().lock() {
            m.remove(&job_id);
        }
        let (success, code) = if cancelled { (false, None) } else { result };
        if success {
            log::info!("job {job_id} finished");
            on_success();
        } else {
            log::warn!("job {job_id} failed with exit code {code:?}");
        }
        let explanation = if success || cancelled {
            None
        } else {
            let text = log
                .lock()
                .map(|l| l.iter().cloned().collect::<Vec<_>>().join("\n"))
                .unwrap_or_default();
            let e = translate::explain(&text).unwrap_or_else(|| translate::fallback(&text));
            let docker_installed = crate::paths::find_executable("docker").is_some()
                || crate::engine::installed_providers()
                    .iter()
                    .any(|p| p != "WSL");
            let e = translate::for_engine(e, docker_installed);
            log::warn!("job {job_id} explanation: {} | {}", e.title, e.detail);
            if crate::wsl::active() {
                log::debug!(
                    "built-in engine state after job {job_id}:\n{}",
                    crate::wsl::dockerd_log().await
                );
            }
            Some(e)
        };
        let _ = app.emit(
            EVENT_JOB_FINISHED,
            JobFinished {
                job_id,
                success,
                code,
                explanation,
                cancelled,
            },
        );
    });

    Ok(JobStarted { job_id, command })
}

/// Run one step, streaming its output. Returns (success, exit code,
/// cancelled).
async fn run_step(
    app: &AppHandle,
    job_id: u64,
    ddev: &Path,
    step: &Step,
    log: &Arc<Mutex<VecDeque<String>>>,
    cancel: &tokio::sync::Notify,
) -> (bool, Option<i32>, bool) {
    let mut cmd = process::ddev_command(ddev, step.cwd.as_deref());
    cmd.args(&step.args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .stdin(std::process::Stdio::null());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            log::error!("couldn't start {}: {e}", ddev.display());
            let line = format!("Couldn't run DDEV: {e}");
            remember(log, &line);
            let _ = app.emit(
                EVENT_JOB_OUTPUT,
                JobOutput {
                    job_id,
                    stream: "stderr",
                    line,
                },
            );
            return (false, None, false);
        }
    };

    let stream = |reader: Option<Box<dyn tokio::io::AsyncRead + Unpin + Send>>,
                  name: &'static str| {
        let app = app.clone();
        let log = log.clone();
        async move {
            if let Some(r) = reader {
                let mut lines = BufReader::new(r).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    remember(&log, &line);
                    let _ = app.emit(
                        EVENT_JOB_OUTPUT,
                        JobOutput {
                            job_id,
                            stream: name,
                            line,
                        },
                    );
                }
            }
        }
    };
    let out = child
        .stdout
        .take()
        .map(|o| Box::new(o) as Box<dyn tokio::io::AsyncRead + Unpin + Send>);
    let err = child
        .stderr
        .take()
        .map(|e| Box::new(e) as Box<dyn tokio::io::AsyncRead + Unpin + Send>);
    let finished = async {
        tokio::join!(stream(out, "stdout"), stream(err, "stderr"));
    };
    tokio::select! {
        _ = finished => match child.wait().await {
            Ok(s) => (s.success(), s.code(), false),
            Err(_) => (false, None, false),
        },
        _ = cancel.notified() => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            log::info!("job {job_id} cancelled");
            (false, None, true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"level":"info","msg":"listing","raw":[{"approot":"/Users/me/Sites/demo","docroot":"","httpsurl":"https://demo.ddev.site","httpurl":"http://demo.ddev.site","mailpit_https_url":"https://demo.ddev.site:8026","mailpit_url":"http://demo.ddev.site:8025","mutagen_enabled":false,"name":"demo","nodejs_version":"22","primary_url":"https://demo.ddev.site","router":"traefik","router_disabled":false,"shortroot":"~/Sites/demo","status":"running","status_desc":"running","type":"laravel","some_future_field":123}],"time":"2026-12-21T10:00:00Z"}"#;

    #[test]
    fn parses_ddev_list_json() {
        let projects = parse_list_output(SAMPLE).unwrap();
        assert_eq!(projects.len(), 1);
        let p = &projects[0];
        assert_eq!(p.name, "demo");
        assert_eq!(p.status, "running");
        assert_eq!(p.project_type, "laravel");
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
