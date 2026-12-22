//! Live site logs: `ddev logs -f` streamed to the UI until stopped.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::oneshot;

use crate::ddev::validate_project_name;
use crate::error::AppResult;
use crate::process;

pub const EVENT_LOG_LINE: &str = "logs://line";
pub const EVENT_LOG_ENDED: &str = "logs://ended";

/// How many earlier lines to show when a stream starts.
const TAIL: &str = "--tail=500";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LogService {
    Web,
    Db,
}

impl LogService {
    fn as_arg(self) -> &'static str {
        match self {
            LogService::Web => "web",
            LogService::Db => "db",
        }
    }
}

/// `ddev` arguments for following a site's logs.
pub fn args(project: &str, service: LogService) -> AppResult<Vec<String>> {
    validate_project_name(project)?;
    Ok(vec![
        "logs".into(),
        "-f".into(),
        TAIL.into(),
        "-s".into(),
        service.as_arg().into(),
        project.into(),
    ])
}

/// Running log streams, so they can be stopped.
#[derive(Default)]
pub struct LogStreams {
    next: AtomicU64,
    stops: Mutex<HashMap<u64, oneshot::Sender<()>>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogLine {
    stream_id: u64,
    line: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LogEnded {
    stream_id: u64,
    /// Set when the stream stopped by itself, not because it was closed.
    message: Option<String>,
}

impl LogStreams {
    pub fn start(&self, app: &AppHandle, ddev: &Path, args: Vec<String>) -> AppResult<u64> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut child = process::ddev_command(ddev, None)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .stdin(std::process::Stdio::null())
            .spawn()?;
        let (tx, mut rx) = oneshot::channel();
        if let Ok(mut map) = self.stops.lock() {
            map.insert(id, tx);
        }
        let out = child.stdout.take();
        let err = child.stderr.take();
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            let emit = |line: String| {
                let _ = app.emit(
                    EVENT_LOG_LINE,
                    LogLine {
                        stream_id: id,
                        line,
                    },
                );
            };
            let mut out = out.map(|o| BufReader::new(o).lines());
            let mut err = err.map(|e| BufReader::new(e).lines());
            let mut last_err = None;
            let stopped = loop {
                tokio::select! {
                    _ = &mut rx => break true,
                    line = async { match out.as_mut() { Some(l) => l.next_line().await, None => std::future::pending().await } } => {
                        match line {
                            Ok(Some(l)) => emit(l),
                            _ => out = None,
                        }
                    }
                    line = async { match err.as_mut() { Some(l) => l.next_line().await, None => std::future::pending().await } } => {
                        match line {
                            Ok(Some(l)) => { last_err = Some(l.clone()); emit(l) }
                            _ => err = None,
                        }
                    }
                }
                if out.is_none() && err.is_none() {
                    break false;
                }
            };
            // Dropping the child (kill_on_drop) ends `ddev logs`.
            let _ = child.start_kill();
            let message = if stopped {
                None
            } else {
                Some(last_err.map_or_else(
                    || "The log stream ended. The site may have stopped.".to_string(),
                    |e| crate::translate::explain(&e).map_or(e, |x| x.title),
                ))
            };
            let _ = app.emit(
                EVENT_LOG_ENDED,
                LogEnded {
                    stream_id: id,
                    message,
                },
            );
        });
        Ok(id)
    }

    pub fn stop(&self, id: u64) {
        if let Some(tx) = self.stops.lock().ok().and_then(|mut m| m.remove(&id)) {
            let _ = tx.send(());
        }
    }
}

/// `ddev delete` arguments. Files are never touched; with `keep_backup`
/// DDEV saves a database snapshot first.
pub fn remove_args(project: &str, keep_backup: bool) -> AppResult<Vec<String>> {
    validate_project_name(project)?;
    let mut args = vec!["delete".to_string()];
    if !keep_backup {
        args.push("--omit-snapshot".into());
    }
    args.push("--yes".into());
    args.push(project.into());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_args() {
        assert_eq!(
            args("demo", LogService::Db).unwrap(),
            vec!["logs", "-f", "--tail=500", "-s", "db", "demo"]
        );
        assert!(args("--all", LogService::Web).is_err());
    }

    #[test]
    fn remove_args_keep_or_skip_backup() {
        assert_eq!(
            remove_args("demo", true).unwrap(),
            vec!["delete", "--yes", "demo"]
        );
        assert_eq!(
            remove_args("demo", false).unwrap(),
            vec!["delete", "--omit-snapshot", "--yes", "demo"]
        );
        assert!(remove_args("-x", true).is_err());
    }
}
