//! A terminal inside the site (`ddev ssh`), for people who want one. It is
//! an extra: everything else in Portside works without it. Output arrives
//! as `term://data` events; the window sends key presses back.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use portable_pty::{native_pty_system, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use crate::error::{AppError, AppResult};

static NEXT: AtomicU64 = AtomicU64::new(1);

struct Session {
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
}

#[derive(Default)]
pub struct Terminals(Mutex<HashMap<u64, Session>>);

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    id: u64,
    data: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Ended {
    id: u64,
}

fn failed(e: impl std::fmt::Display) -> AppError {
    log::warn!("terminal: {e}");
    AppError::Fix(
        "Portside couldn't open a terminal for this site. Make sure it's running, then try again."
            .into(),
    )
}

/// Keep only whole UTF-8 characters; carry the rest to the next read.
pub fn split_utf8(buf: &[u8]) -> (String, Vec<u8>) {
    match std::str::from_utf8(buf) {
        Ok(s) => (s.to_string(), Vec::new()),
        Err(e) if e.error_len().is_none() => {
            let cut = e.valid_up_to();
            (
                String::from_utf8_lossy(&buf[..cut]).into_owned(),
                buf[cut..].to_vec(),
            )
        }
        Err(_) => (String::from_utf8_lossy(buf).into_owned(), Vec::new()),
    }
}

impl Terminals {
    /// Run `cmd` (a ready DDEV command) in a new terminal.
    pub fn open(
        &self,
        app: &AppHandle,
        cmd: std::process::Command,
        cols: u16,
        rows: u16,
    ) -> AppResult<u64> {
        let pty = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(failed)?;
        let mut builder = CommandBuilder::new(cmd.get_program());
        builder.args(cmd.get_args());
        for (k, v) in cmd.get_envs() {
            match v {
                Some(v) => builder.env(k, v),
                None => builder.env_remove(k),
            }
        }
        builder.env("TERM", "xterm-256color");
        if let Some(dir) = cmd.get_current_dir() {
            builder.cwd(dir);
        }
        let child = pty.slave.spawn_command(builder).map_err(failed)?;
        drop(pty.slave);
        let mut reader = pty.master.try_clone_reader().map_err(failed)?;
        let writer = pty.master.take_writer().map_err(failed)?;
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let app2 = app.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut carry: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        carry.extend_from_slice(&buf[..n]);
                        let (text, rest) = split_utf8(&carry);
                        carry = rest;
                        if !text.is_empty() {
                            let _ = app2.emit("term://data", Data { id, data: text });
                        }
                    }
                }
            }
            let _ = app2.emit("term://ended", Ended { id });
        });
        self.0.lock().map_err(failed)?.insert(
            id,
            Session {
                writer,
                master: pty.master,
                child,
            },
        );
        log::info!("terminal {id} opened");
        Ok(id)
    }

    pub fn write(&self, id: u64, data: &str) -> AppResult<()> {
        let mut all = self.0.lock().map_err(failed)?;
        let s = all.get_mut(&id).ok_or_else(|| failed("no such terminal"))?;
        s.writer.write_all(data.as_bytes()).map_err(failed)?;
        s.writer.flush().map_err(failed)
    }

    pub fn resize(&self, id: u64, cols: u16, rows: u16) -> AppResult<()> {
        let all = self.0.lock().map_err(failed)?;
        if let Some(s) = all.get(&id) {
            s.master
                .resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(failed)?;
        }
        Ok(())
    }

    pub fn close(&self, id: u64) {
        if let Ok(mut all) = self.0.lock() {
            if let Some(mut s) = all.remove(&id) {
                let _ = s.child.kill();
                log::info!("terminal {id} closed");
            }
        }
    }

    /// Close every terminal (when Portside quits).
    pub fn close_all(&self) {
        if let Ok(mut all) = self.0.lock() {
            for (_, mut s) in all.drain() {
                let _ = s.child.kill();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_keeps_partial_characters_for_later() {
        let bytes = "héllo".as_bytes();
        let (a, rest) = split_utf8(&bytes[..2]);
        assert_eq!(a, "h");
        assert_eq!(rest, vec![bytes[1]]);
        let mut joined = rest;
        joined.extend_from_slice(&bytes[2..]);
        assert_eq!(split_utf8(&joined).0, "éllo");
    }
}
