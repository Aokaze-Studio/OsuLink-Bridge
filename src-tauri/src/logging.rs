/*
 * GNU Affero General Public License v3.0
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use chrono::Local;
use tauri::{AppHandle, Manager};

use crate::env::{APP_NAME, VERSION};

pub(crate) const LOG_FILE_NAME: &str = "osulink-log.log";
const ERROR_PAGE: &str = "error.html";

#[derive(Clone, Copy)]
pub(crate) enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn tag(self) -> &'static str {
        match self {
            Level::Info => "INFORMASI",
            Level::Warn => "PERINGATAN",
            Level::Error => "GAGAL",
        }
    }

    fn parse(value: &str) -> Level {
        match value.trim().to_ascii_lowercase().as_str() {
            "warn" | "warning" => Level::Warn,
            "error" => Level::Error,
            _ => Level::Info,
        }
    }
}

#[derive(Default)]
struct Inner {
    path: Option<PathBuf>,
    app: Option<AppHandle>,
    crashed: bool,
    buffer: Vec<String>,
}

static INNER: OnceLock<Mutex<Inner>> = OnceLock::new();

fn inner() -> &'static Mutex<Inner> {
    INNER.get_or_init(|| Mutex::new(Inner::default()))
}

pub(crate) fn init(app: &AppHandle, dir: &Path) {
    let path = dir.join(LOG_FILE_NAME);
    let _ = File::create(&path);
    {
        let mut state = inner().lock().unwrap();
        state.path = Some(path);
        state.app = Some(app.clone());
        state.crashed = false;
    }
    info(format!("{APP_NAME} {VERSION} dijalankan"));
}

pub(crate) fn attach(app: &AppHandle) {
    let mut state = inner().lock().unwrap();
    state.app = Some(app.clone());
}

pub(crate) fn install_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let payload = if let Some(message) = info.payload().downcast_ref::<&str>() {
            (*message).to_string()
        } else if let Some(message) = info.payload().downcast_ref::<String>() {
            message.clone()
        } else {
            "panic tanpa pesan".to_string()
        };
        let location = info
            .location()
            .map(|place| format!("{}:{}", place.file(), place.line()))
            .unwrap_or_else(|| "lokasi tidak diketahui".to_string());
        crash(format!("panic di {location}: {payload}"));
        std::thread::sleep(std::time::Duration::from_millis(500));
    }));
}

pub(crate) fn info(message: impl Into<String>) {
    write(Level::Info, message.into());
}

pub(crate) fn warn(message: impl Into<String>) {
    write(Level::Warn, message.into());
}

pub(crate) fn error(message: impl Into<String>) {
    write(Level::Error, message.into());
}

pub(crate) fn log_level(level: &str, message: impl Into<String>) {
    write(Level::parse(level), message.into());
}

pub(crate) fn crash(message: impl Into<String>) {
    crash_with(message.into(), false);
}

pub(crate) fn crash_recoverable(message: impl Into<String>) {
    crash_with(message.into(), true);
}

fn crash_with(message: String, allow_skip: bool) {
    error(message);
    let app = {
        let mut state = inner().lock().unwrap();
        if state.crashed {
            return;
        }
        state.crashed = true;
        state.app.clone()
    };
    if let Some(app) = app {
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.show();
            let _ = window.set_focus();
            let page = if allow_skip {
                "error.html?skip=1"
            } else {
                ERROR_PAGE
            };
            let _ = window.eval(&format!("window.location.replace('{page}')"));
        }
    }
}

pub(crate) fn reset_crash() {
    inner().lock().unwrap().crashed = false;
}

pub(crate) fn read_file() -> String {
    let (path, fallback) = {
        let state = inner().lock().unwrap();
        (state.path.clone(), state.buffer.join("\n"))
    };
    let Some(path) = path else {
        return fallback;
    };
    let mut text = String::new();
    if let Ok(mut file) = File::open(path) {
        let _ = file.read_to_string(&mut text);
    }
    if text.is_empty() { fallback } else { text }
}

fn write(level: Level, message: String) {
    let time = Local::now().format("%H:%M:%S").to_string();
    let line = format!("[{time}] [{}] {message}", level.tag());
    let mut state = inner().lock().unwrap();
    if let Some(path) = &state.path {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{line}");
            return;
        }
    }
    state.buffer.push(line);
    if state.buffer.len() > 200 {
        state.buffer.remove(0);
    }
}
