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
    let message = message.into();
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
            let _ = window.eval(&format!("window.location.replace('{ERROR_PAGE}')"));
        }
    }
}

pub(crate) fn read_file() -> String {
    let path = inner().lock().unwrap().path.clone();
    let Some(path) = path else {
        return String::new();
    };
    let mut text = String::new();
    if let Ok(mut file) = File::open(path) {
        let _ = file.read_to_string(&mut text);
    }
    text
}

fn write(level: Level, message: String) {
    let time = Local::now().format("%H:%M:%S").to_string();
    let state = inner().lock().unwrap();
    if let Some(path) = &state.path {
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "[{time}] [{}] {message}", level.tag());
        }
    }
}
