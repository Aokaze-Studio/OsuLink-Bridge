/*
 * GNU Affero General Public License v3.0
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::path::{Path, PathBuf};

use crate::env::{APP_NAME, AUTOSTART_DESKTOP_FILE, HIDDEN_ARG};

fn config_home() -> Option<PathBuf> {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        return Some(config);
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .map(|home| home.join(".config"))
}

fn entry_path() -> Option<PathBuf> {
    Some(config_home()?.join("autostart").join(AUTOSTART_DESKTOP_FILE))
}

fn launch_target() -> Result<PathBuf, String> {
    if let Some(appimage) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        if appimage.is_file() {
            return Ok(appimage);
        }
    }
    std::env::current_exe().map_err(|error| format!("path aplikasi tidak terbaca: {error}"))
}

fn quote(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if raw.contains(' ') || raw.contains('\t') {
        format!("\"{raw}\"")
    } else {
        raw.into_owned()
    }
}

fn exec_target(contents: &str) -> Option<PathBuf> {
    let exec = contents
        .lines()
        .find_map(|line| line.strip_prefix("Exec="))?
        .trim();
    let target = match exec.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => exec.split_whitespace().next()?,
    };
    if target.is_empty() {
        None
    } else {
        Some(PathBuf::from(target))
    }
}

pub(crate) fn is_enabled() -> Result<bool, String> {
    let Some(entry) = entry_path() else {
        return Ok(false);
    };
    let Ok(contents) = std::fs::read_to_string(&entry) else {
        return Ok(false);
    };
    Ok(exec_target(&contents).is_some_and(|target| target.is_file()))
}

pub(crate) fn enable() -> Result<bool, String> {
    let target = launch_target()?;
    let entry = entry_path().ok_or_else(|| {
        "HOME/XDG_CONFIG_HOME tidak diketahui, autostart tidak dapat diterapkan".to_string()
    })?;

    if let Some(dir) = entry.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("folder autostart tidak bisa dibuat: {error}"))?;
    }

    let contents = format!(
        "[Desktop Entry]\n\
Type=Application\n\
Version=1.0\n\
Name={APP_NAME}\n\
Comment=Remote beatmap downloads for osu!lazer\n\
Exec={} {HIDDEN_ARG}\n\
Terminal=false\n\
StartupNotify=false\n\
NoDisplay=true\n\
Hidden=false\n\
X-GNOME-Autostart-enabled=true\n\
X-GNOME-Autostart-Delay=8\n\
X-KDE-autostart-after=panel\n",
        quote(&target),
    );

    std::fs::write(&entry, contents)
        .map_err(|error| format!("entri autostart tidak bisa ditulis: {error}"))?;
    is_enabled()
}

pub(crate) fn disable() -> Result<bool, String> {
    if let Some(entry) = entry_path() {
        match std::fs::remove_file(&entry) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("entri autostart tidak bisa dihapus: {error}")),
        }
    }
    is_enabled()
}
