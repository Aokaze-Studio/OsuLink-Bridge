/*
 * MIT License
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use crate::env::{GAME_PATH_ENV, LEGACY_GAME_PATH_ENV};
#[cfg(target_os = "linux")]
use crate::env::{HOME_ENV, PATH_ENV};
#[cfg(target_os = "windows")]
use crate::env::{LOCAL_APP_DATA_ENV, PROGRAM_FILES_ENV};

pub(crate) fn launch_game(path: &Path) -> Result<String, String> {
    if !path.exists() {
        return Err("downloaded file is missing".to_string());
    }
    validate_osz(path)?;

    let osz = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };

    if let Ok(custom) = env::var(GAME_PATH_ENV).or_else(|_| env::var(LEGACY_GAME_PATH_ENV)) {
        let exe = PathBuf::from(custom);
        if exe.exists() {
            let name = exe
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "osu!".to_string());
            return launch_with_executable(&exe, &osz, &name);
        }
        eprintln!(
            "OsuLink: game executable override does not exist: {}",
            exe.display()
        );
    }

    if let Some(exe) = find_lazer_executable() {
        return launch_with_executable(&exe, &osz, "osu!lazer");
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(exe) = find_stable_executable() {
            return launch_with_executable(&exe, &osz, "osu! stable");
        }
    }

    #[cfg(target_os = "linux")]
    {
        if flatpak_osu_installed() {
            return launch_flatpak(&osz);
        }
    }

    if let Some(result) = open_with_default_handler(&osz) {
        return result;
    }

    eprintln!(
        "OsuLink: no osu! executable was found. \
         Set OSULINK_GAME_PATH to the osu!lazer or osu! stable executable."
    );
    Err(
        "osu! tidak ditemukan. Pastikan osu!lazer (atau osu! stable di Windows) \
         terpasang, atau set OSULINK_GAME_PATH ke file executable osu!."
            .to_string(),
    )
}

#[cfg(target_os = "linux")]
fn open_with_default_handler(path: &Path) -> Option<Result<String, String>> {
    let (program, args): (&str, &[&str]) = if command_exists("xdg-open") {
        ("xdg-open", &[])
    } else if command_exists("gio") {
        ("gio", &["open"])
    } else {
        return None;
    };

    let status = Command::new(program)
        .args(args)
        .arg(path)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    match status {
        Ok(status) if status.success() => Some(Ok(format!(
            "{} dibuka; osu! akan mengimpor otomatis.",
            kind_label(path)
        ))),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn open_with_default_handler(path: &Path) -> Option<Result<String, String>> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = Command::new("cmd")
        .arg("/C")
        .arg("start")
        .arg("")
        .arg(path)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    match status {
        Ok(status) if status.success() => Some(Ok(format!(
            "{} dibuka; osu! akan mengimpor otomatis.",
            kind_label(path)
        ))),
        _ => None,
    }
}

fn kind_label(path: &Path) -> &'static str {
    if path.extension().and_then(|e| e.to_str()) == Some("osk") {
        "Skin"
    } else {
        "Beatmap"
    }
}

fn validate_osz(path: &Path) -> Result<(), String> {
    use std::io::Read;

    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("osz");
    let mut file = std::fs::File::open(path)
        .map_err(|e| format!("gagal membaca .{extension}: {e}"))?;
    let mut magic = [0u8; 4];
    let read = file
        .read(&mut magic)
        .map_err(|e| format!("gagal membaca .{extension}: {e}"))?;
    if read < 4 || (magic != *b"PK\x03\x04" && magic != *b"PK\x05\x06") {
        return Err(format!(
            "file .{extension} tidak valid (bukan arsip ZIP). Unduhan mungkin gagal; \
             kirim ulang {} dari HP.",
            if extension == "osk" { "skin" } else { "beatmap" }
        ));
    }
    Ok(())
}

fn launch_with_executable(exe: &Path, osz: &Path, client: &str) -> Result<String, String> {
    eprintln!(
        "OsuLink: sending {} to {} ({})",
        osz.display(),
        client,
        exe.display()
    );

    let mut attempt = 0;
    loop {
        attempt += 1;
        focus_game_window();

        let mut command = Command::new(exe);
        command.arg(osz);

        #[cfg(target_os = "windows")]
        if let Some(dir) = exe.parent() {
            command.current_dir(dir);
        }

        let mut child = command
            .spawn()
            .map_err(|e| format!("gagal membuka {client} ({}): {e}", exe.display()))?;

        let deadline = std::time::Instant::now() + std::time::Duration::from_millis(3200);
        let exit = loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                _ => break None,
            }
        };

        match exit {
            Some(status) if status.success() => {
                schedule_focus();
                return Ok(format!(
                    "{} dikirim ke {client} yang sedang berjalan",
                    kind_label(osz)
                ));
            }
            None => {
                schedule_focus();
                return Ok(format!("{client} dibuka dan impor dimulai"));
            }
            Some(status) if attempt == 1 => {
                eprintln!(
                    "OsuLink: {} exited with {:?}, retrying import once",
                    client,
                    status.code()
                );
                std::thread::sleep(std::time::Duration::from_millis(1200));
            }
            Some(status) => {
                schedule_focus();
                return Err(format!(
                    "{client} menolak impor (exit code {}). \
                     Jika game baru dibuka, tunggu sampai menu utama lalu coba lagi.",
                    status.code().unwrap_or(-1)
                ));
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn launch_flatpak(osz: &Path) -> Result<String, String> {
    focus_game_window();

    Command::new("flatpak")
        .args(["run", "--file-forwarding", "sh.ppy.osu", "@@"])
        .arg(osz)
        .arg("@@")
        .spawn()
        .map_err(|e| format!("gagal membuka osu!lazer Flatpak: {e}"))?;

    schedule_focus();
    Ok(format!(
        "{} dikirim ke osu!lazer (Flatpak)",
        kind_label(osz)
    ))
}

#[cfg(target_os = "linux")]
fn flatpak_osu_installed() -> bool {
    Command::new("flatpak")
        .args(["info", "sh.ppy.osu"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn schedule_focus() {
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(2500));
        focus_game_window();
    });
}

#[cfg(target_os = "windows")]
fn focus_game_window() {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let script = r#"$p = Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Path -like '*osulazer*' } | Select-Object -First 1; if (-not $p) { $p = Get-Process -Name 'osu!' -ErrorAction SilentlyContinue | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -First 1 }; if ($p) { $t = Add-Type -MemberDefinition '[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd); [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);' -Name Win32 -Namespace OsuLink -PassThru; $t::ShowWindow($p.MainWindowHandle, 9) | Out-Null; $t::SetForegroundWindow($p.MainWindowHandle) | Out-Null }"#;
    let _ = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-Command",
            script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(target_os = "linux")]
fn focus_game_window() {
    if command_exists("wmctrl") {
        let _ = Command::new("wmctrl")
            .args(["-a", "osu!"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    } else if command_exists("xdotool") {
        let _ = Command::new("xdotool")
            .args(["search", "--name", "osu!", "windowactivate"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
}

fn find_lazer_executable() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = lazer_candidates()
        .into_iter()
        .filter(|path| path.exists() && path.is_file() && !is_import_helper(path))
        .collect();

    candidates.sort_by_key(|path| game_candidate_rank(path));
    candidates.into_iter().next()
}

fn is_import_helper(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    [
        "osu-import",
        "osu-launcher",
        "osu-protocol",
        "osu-handler",
        "osu-wine",
        "osulink",
        "osu-link",
        "osu_link",
        "osu link",
    ]
    .iter()
    .any(|helper| name.contains(helper))
}

fn game_candidate_rank(path: &Path) -> u8 {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name.ends_with(".appimage") {
        0
    } else if name == "osu!" || name.starts_with("osu-lazer") {
        1
    } else {
        2
    }
}

#[cfg(target_os = "windows")]
fn find_stable_executable() -> Option<PathBuf> {
    stable_candidates()
        .into_iter()
        .find(|path| path.exists() && path.is_file())
}

#[cfg(target_os = "windows")]
fn stable_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(local) = env::var(LOCAL_APP_DATA_ENV) {
        candidates.push(PathBuf::from(local).join("osu!").join("osu!.exe"));
    }
    if let Ok(program_files) = env::var(PROGRAM_FILES_ENV) {
        candidates.push(PathBuf::from(program_files).join("osu!").join("osu!.exe"));
    }

    candidates.extend(windows_stable_association_paths());
    candidates
}

#[cfg(target_os = "windows")]
fn windows_stable_association_paths() -> Vec<PathBuf> {
    let mut found = Vec::new();

    for key in [
        r"HKCU\Software\Classes\osu!\shell\open\command",
        r"HKLM\Software\Classes\osu!\shell\open\command",
        r"HKCU\Software\Classes\osustable.File.osz\shell\open\command",
        r"HKLM\Software\Classes\osustable.File.osz\shell\open\command",
    ] {
        let Ok(output) = Command::new("reg").args(["query", key, "/ve"]).output() else {
            continue;
        };
        if !output.status.success() {
            continue;
        }

        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let Some((_, raw)) = line.split_once("REG_SZ") else {
                continue;
            };
            let Some(executable) = windows_command_executable(raw) else {
                continue;
            };
            let lower = executable.to_ascii_lowercase();

            if !lower.ends_with("osu!.exe") || lower.contains("osulazer") {
                continue;
            }
            let candidate = PathBuf::from(executable);
            if candidate.exists() && !found.contains(&candidate) {
                found.push(candidate);
            }
        }
    }

    found
}

#[cfg(target_os = "windows")]
fn windows_command_executable(raw: &str) -> Option<String> {
    let value = raw.trim();
    if let Some(rest) = value.strip_prefix('"') {
        let end = rest.find('"')?;
        return Some(rest[..end].to_string());
    }
    let lower = value.to_ascii_lowercase();
    let end = lower.find(".exe")? + 4;
    Some(value[..end].trim().to_string())
}

#[cfg(target_os = "windows")]
fn lazer_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(local) = env::var(LOCAL_APP_DATA_ENV) {
        let local = PathBuf::from(local);
        candidates.push(local.join("osulazer").join("osu!.exe"));
        candidates.push(local.join("Programs").join("osulazer").join("osu!.exe"));
    }
    if let Ok(program_files) = env::var(PROGRAM_FILES_ENV) {
        candidates.push(
            PathBuf::from(program_files)
                .join("osu!lazer")
                .join("osu!.exe"),
        );
    }

    candidates.extend(windows_registry_lazer_paths());
    candidates
}

#[cfg(target_os = "windows")]
fn windows_registry_lazer_paths() -> Vec<PathBuf> {
    let mut found = Vec::new();

    for hive in ["HKCU", "HKLM"] {
        let key = format!(r"{hive}\Software\Microsoft\Windows\CurrentVersion\Uninstall");
        let Ok(output) = Command::new("reg")
            .args(["query", &key, "/s", "/f", "osu!lazer", "/d"])
            .output()
        else {
            continue;
        };
        if !output.status.success() {
            continue;
        }

        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let Some((_, raw)) = line.split_once("REG_SZ") else {
                continue;
            };
            let raw = raw.trim().trim_matches('"');
            let path = raw
                .trim_end_matches(|c: char| c == ',' || c.is_ascii_digit())
                .trim_matches('"');
            if path.to_ascii_lowercase().ends_with("osu!.exe") {
                let candidate = PathBuf::from(path);
                if candidate.exists() && !found.contains(&candidate) {
                    found.push(candidate);
                }
            }
        }
    }

    found
}

#[cfg(target_os = "linux")]
fn lazer_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    for name in ["osu!", "osu-lazer", "osu-lazer-bin"] {
        if let Some(found) = find_in_path(name) {
            candidates.push(found);
        }
    }
    candidates.push(PathBuf::from("/usr/bin/osu!"));
    candidates.push(PathBuf::from("/usr/bin/osu-lazer"));
    candidates.push(PathBuf::from("/usr/bin/osu-lazer-bin"));
    candidates.push(PathBuf::from("/opt/osu-lazer/osu!"));
    candidates.push(PathBuf::from("/opt/osu-lazer/osu-lazer"));

    candidates.extend(desktop_entry_executables());
    candidates.extend(appimage_candidates());
    candidates
}

#[cfg(target_os = "linux")]
fn appimage_candidates() -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![PathBuf::from("/opt"), PathBuf::from("/usr/local/bin")];

    if let Ok(home) = env::var(HOME_ENV) {
        let home = PathBuf::from(home);
        dirs.push(home.clone());
        for dir in ["Applications", "Downloads", "Desktop", "bin"] {
            dirs.push(home.join(dir));
        }
        dirs.push(home.join(".local").join("bin"));
    }

    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if name.starts_with("osu") && name.ends_with(".appimage") && path.is_file() {
                found.push(path);
            }
        }
    }

    found
}

#[cfg(target_os = "linux")]
fn desktop_entry_executables() -> Vec<PathBuf> {
    let mut dirs = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
    ];
    if let Ok(home) = env::var(HOME_ENV) {
        let home = PathBuf::from(home);
        dirs.push(home.join(".local").join("share").join("applications"));
        dirs.push(
            home.join(".local")
                .join("share")
                .join("flatpak")
                .join("exports")
                .join("share")
                .join("applications"),
        );
    }

    let mut found = Vec::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(contents) = std::fs::read_to_string(&path) else {
                continue;
            };
            let looks_like_osu = path
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase().contains("osu"))
                .unwrap_or(false)
                || contents.to_ascii_lowercase().contains("osu!");
            if !looks_like_osu {
                continue;
            }

            for line in contents.lines() {
                let Some(exec) = line.strip_prefix("Exec=") else {
                    continue;
                };
                if let Some(program) = desktop_exec_program(exec) {
                    if !found.contains(&program) {
                        found.push(program);
                    }
                }
            }
        }
    }
    found
}

#[cfg(target_os = "linux")]
fn desktop_exec_program(exec: &str) -> Option<PathBuf> {
    let mut tokens = split_exec_line(exec).into_iter();
    let mut program = tokens.next()?;

    if program == "env" {
        program = tokens.find(|token| !token.contains('='))?;
    }

    let name = program.to_ascii_lowercase();
    if name == "flatpak" || name.ends_with("/flatpak") {
        return None;
    }
    let file_name = name.rsplit('/').next().unwrap_or(name.as_str());

    if !file_name.contains("osu") && !file_name.ends_with(".appimage") {
        return None;
    }
    if [
        "osu-import",
        "osu-launcher",
        "osu-protocol",
        "osu-handler",
        "osu-wine",
    ]
    .iter()
    .any(|helper| file_name.contains(helper))
    {
        return None;
    }

    let path = if program.contains('/') {
        PathBuf::from(program)
    } else {
        find_in_path(&program)?
    };
    if path.is_file() { Some(path) } else { None }
}

#[cfg(target_os = "linux")]
fn split_exec_line(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut quoted = false;
    let mut escaped = false;

    for ch in value.chars() {
        if escaped {
            current.push(ch);
            escaped = false;
            continue;
        }
        match ch {
            '\\' if !quoted => escaped = true,
            '"' => quoted = !quoted,
            ' ' | '\t' if !quoted => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    tokens
        .into_iter()
        .filter(|token| !token.is_empty() && !token.starts_with('%'))
        .collect()
}

#[cfg(target_os = "linux")]
fn find_in_path(name: &str) -> Option<PathBuf> {
    let path = env::var_os(PATH_ENV)?;
    env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.exists())
}

#[cfg(target_os = "linux")]
fn command_exists(name: &str) -> bool {
    find_in_path(name).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_helpers_are_never_selected_as_the_game() {
        #[cfg(target_os = "linux")]
        {
            assert!(desktop_exec_program("osu-import.sh %F").is_none());
            assert!(desktop_exec_program("/opt/osu/osu-launcher.sh %F").is_none());
            assert!(desktop_exec_program("/opt/osu/osu-protocol.sh %u").is_none());
        }

        assert!(is_import_helper(Path::new(
            "/home/user/Applications/OsuLink Bridge_0.1.0_amd64.AppImage"
        )));
        assert!(is_import_helper(Path::new(
            "/home/user/.local/bin/osulink-bridge.AppImage"
        )));
        assert!(!is_import_helper(Path::new("/home/user/osu-lazer.AppImage")));

        if let Some(path) = find_lazer_executable() {
            eprintln!("selected osu! executable: {}", path.display());
            assert!(path.is_file());
            assert!(!is_import_helper(&path));
        }
    }
}
