/*
 * GNU Affero General Public License v3.0
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::{
    collections::{HashMap, hash_map::RandomState},
    hash::{BuildHasher, Hasher},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::env::{
    APP_NAME, COMPUTER_NAME_ENV, DEFAULT_HTTP_PORT, DOWNLOAD_DIR_NAME, HIDDEN_ARG, HOSTNAME_ENV,
    LOOPBACK_HOST, TOKEN_FILE, VERSION,
};

#[cfg(target_os = "linux")]
mod autostart;
mod env;
mod game;
mod http;
mod link;
mod logging;

use http::{
    downloads::{import_download, list_downloads},
    server,
};

#[derive(Clone)]
struct AppState {
    token: String,
    port: u16,
    name: String,
    download_dir: PathBuf,
    downloads: Arc<Mutex<HashMap<String, DownloadJob>>>,
    link: Arc<link::LinkState>,
}

#[derive(Clone, Serialize)]
struct DownloadJob {
    id: String,
    status: String,
    progress: f64,
    downloaded_bytes: u64,
    total_bytes: u64,
    error: Option<String>,
    file_name: Option<String>,
    import_status: String,
    created_at: u64,
    beatmapset_id: Option<i64>,
    beatmap_id: Option<i64>,
    mode: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    kind: String,
}

#[derive(Deserialize)]
struct StartDownload {
    download_url: String,

    #[serde(default)]
    fallback_urls: Vec<String>,
    #[serde(default)]
    beatmapset_id: Option<i64>,
    #[serde(default)]
    beatmap_id: Option<i64>,
    #[serde(default)]
    mode: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    artist: Option<String>,
    #[serde(default)]
    kind: Option<String>,
}

#[derive(Serialize)]
struct BridgeInfo {
    name: String,
    version: String,
}

pub(crate) fn random_hex(bytes: usize) -> String {
    let mut out = String::with_capacity(bytes * 2);
    let mut counter: u64 = 0;
    while out.len() < bytes * 2 {
        let state = RandomState::new();
        let mut hasher = state.build_hasher();
        hasher.write_u128(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        hasher.write_u32(std::process::id());
        hasher.write_u64(counter);
        out.push_str(&format!("{:016x}", hasher.finish()));
        counter += 1;
    }
    out.truncate(bytes * 2);
    out
}

fn computer_name() -> String {
    if let Ok(value) = std::env::var(COMPUTER_NAME_ENV) {
        if !value.trim().is_empty() {
            return value.trim().to_string();
        }
    }
    if let Ok(value) = std::env::var(HOSTNAME_ENV) {
        if !value.trim().is_empty() {
            return value.trim().to_string();
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(value) = std::fs::read_to_string("/etc/hostname") {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return trimmed.to_string();
            }
        }
        if let Ok(output) = std::process::Command::new("hostname").output() {
            let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Ok(output) = std::process::Command::new("hostname").output() {
            let name = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    "OsuLink PC".to_string()
}

fn load_token(data_dir: &Path) -> String {
    let path = data_dir.join(TOKEN_FILE);
    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if trimmed.len() >= 24 {
            return trimmed.to_string();
        }
    }
    let token = random_hex(24);
    let _ = std::fs::write(path, &token);
    token
}

#[tauri::command]
fn link_info(state: tauri::State<'_, AppState>) -> link::LinkInfo {
    state.link.snapshot()
}

#[tauri::command]
fn pair_accept(state: tauri::State<'_, AppState>, request_id: String) -> bool {
    state.link.decide_pairing(&request_id, true)
}

#[tauri::command]
fn pair_reject(state: tauri::State<'_, AppState>, request_id: String) -> bool {
    state.link.decide_pairing(&request_id, false)
}

#[tauri::command]
fn unpair_device(state: tauri::State<'_, AppState>, device_id: String) -> bool {
    state.link.unpair(&device_id)
}

#[tauri::command]
fn bridge_info(state: tauri::State<'_, AppState>) -> BridgeInfo {
    BridgeInfo {
        name: state.name.clone(),
        version: VERSION.to_string(),
    }
}

#[tauri::command]
fn autostart_enabled(app: tauri::AppHandle) -> Result<bool, String> {

    #[cfg(target_os = "linux")]
    {
        let _ = &app;
        autostart::is_enabled()
    }
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        app.autolaunch().is_enabled().map_err(|e| e.to_string())
    }
}

#[tauri::command]
fn set_autostart(app: tauri::AppHandle, enabled: bool) -> Result<bool, String> {
    #[cfg(target_os = "linux")]
    {
        let _ = &app;
        if enabled {
            autostart::enable()
        } else {
            autostart::disable()
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        use tauri_plugin_autostart::ManagerExt;
        let autolaunch = app.autolaunch();
        if enabled {
            autolaunch.enable().map_err(|e| e.to_string())?;
        } else {
            autolaunch.disable().map_err(|e| e.to_string())?;
        }
        autolaunch.is_enabled().map_err(|e| e.to_string())
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn tray_labels(language: &str) -> (String, String) {
    match language {
        "en" => (format!("Open {APP_NAME}"), "Quit".to_string()),
        "ja" => (format!("{APP_NAME} を開く"), "終了".to_string()),
        _ => (format!("Buka {APP_NAME}"), "Keluar".to_string()),
    }
}

pub(crate) fn refresh_tray_menu(app: &tauri::AppHandle, language: &str) {
    use tauri::menu::{MenuBuilder, MenuItemBuilder};

    let (open_label, quit_label) = tray_labels(language);
    let Ok(open) = MenuItemBuilder::with_id("open", open_label).build(app) else {
        return;
    };
    let Ok(quit) = MenuItemBuilder::with_id("quit", quit_label).build(app) else {
        return;
    };
    let Ok(menu) = MenuBuilder::new(app).items(&[&open, &quit]).build() else {
        return;
    };
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_menu(Some(menu));
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::{
        menu::{MenuBuilder, MenuItemBuilder},
        tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    };

    let (open_label, quit_label) = tray_labels("id");
    let open = MenuItemBuilder::with_id("open", open_label).build(app)?;
    let quit = MenuItemBuilder::with_id("quit", quit_label).build(app)?;
    let menu = MenuBuilder::new(app).items(&[&open, &quit]).build()?;

    let mut tray = TrayIconBuilder::with_id("main")
        .menu(&menu)

        .show_menu_on_left_click(cfg!(target_os = "linux"))
        .tooltip(APP_NAME)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        tray = tray.icon(icon);
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logging::install_panic_hook();

    tauri::Builder::default()

        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            use tauri::Manager;

            logging::attach(app.handle());

            if let Some(window) = app.get_webview_window("main") {
                if let Ok(icon) =
                    tauri::image::Image::from_bytes(include_bytes!("../icons/128x128.png"))
                {
                    let _ = window.set_icon(icon);
                }
            }

            let data_dir = match app.path().app_data_dir() {
                Ok(path) => path,
                Err(error) => {
                    logging::crash(format!("gagal mengakses folder data: {error}"));
                    return Ok(());
                }
            };

            let download_dir = std::env::temp_dir().join(DOWNLOAD_DIR_NAME);
            if let Err(error) = std::fs::create_dir_all(&download_dir) {
                logging::crash(format!("gagal mengakses folder sementara: {error}"));
                return Ok(());
            }
            clean_download_dir(&download_dir);
            logging::init(app.handle(), &download_dir);

            let _ = std::fs::remove_dir_all(data_dir.join("downloads"));
            if let Ok(cache_dir) = app.path().app_cache_dir() {
                let _ = std::fs::remove_dir_all(cache_dir.join("downloads"));
            }

            let tray_ready = match build_tray(app) {
                Ok(()) => true,
                Err(error) => {

                    logging::warn(format!(
                        "ikon tray tidak dapat dibuat ({error}); jendela tetap ditampilkan"
                    ));
                    false
                }
            };

            {
                use tauri_plugin_notification::{Action, ActionType, NotificationExt};

                let _ = app.notification().register_action_types(vec![
                    ActionType::builder(link::NOTIFICATION_ACTION_TYPE)
                        .actions(vec![
                            Action::builder(
                                link::NOTIFICATION_OPEN_ACTION,
                                link::NOTIFICATION_OPEN_LABEL,
                            )
                            .build(),
                        ])
                        .build(),
                ]);

                let handle = app.handle().clone();
                let _ = app.notification().on_action(move |action| {
                    if action.action_id() == link::NOTIFICATION_OPEN_ACTION
                        || action.action_id() == "tap"
                    {
                        show_main_window(&handle);
                    }
                });
            }

            let start_hidden = std::env::args().any(|arg| arg == HIDDEN_ARG);
            if let Some(window) = app.get_webview_window("main") {

                if start_hidden && tray_ready {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            let host = local_ip_address::local_ip()
                .map(|ip| ip.to_string())
                .unwrap_or_else(|_| LOOPBACK_HOST.to_string());
            let name = computer_name();
            let token = load_token(&data_dir);

            let link = match link::LinkState::new(
                &data_dir,
                link::BridgeConfig {
                    host: host.clone(),
                    port: DEFAULT_HTTP_PORT,
                    token: token.clone(),
                    name: name.clone(),
                    version: VERSION.to_string(),
                },
            ) {
                Ok(link) => link,
                Err(error) => {
                    logging::crash(format!("gagal menyiapkan layanan bridge: {error}"));
                    return Ok(());
                }
            };
            link.set_app_handle(app.handle().clone());

            let state = AppState {
                token,
                port: DEFAULT_HTTP_PORT,
                name,
                download_dir,
                downloads: Arc::new(Mutex::new(HashMap::new())),
                link: link.clone(),
            };

            app.manage(state.clone());
            tauri::async_runtime::spawn(server::serve(state));
            tauri::async_runtime::spawn(link.clone().serve());
            tauri::async_runtime::spawn(link.clone().discover());
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            greet,
            bridge_info,
            autostart_enabled,
            set_autostart,
            list_downloads,
            import_download,
            link_info,
            pair_accept,
            pair_reject,
            unpair_device,
            set_bridge_language,
            bridge_log,
            bridge_log_text,
            bridge_crash,
            bridge_reset_error,
            open_external,
            restart_bridge
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[tauri::command]
fn set_bridge_language(language: String, state: tauri::State<'_, AppState>) {
    state.link.set_language(&language);
}

#[tauri::command]
fn bridge_log(level: String, message: String) {
    logging::log_level(&level, message);
}

#[tauri::command]
fn bridge_log_text() -> String {
    logging::read_file()
}

#[tauri::command]
fn bridge_crash(message: String) {
    logging::crash_recoverable(message);
}

#[tauri::command]
fn bridge_reset_error() {
    logging::reset_crash();
}

#[tauri::command]
fn open_external(url: String) {
    let target = url.trim();
    if !(target.starts_with("https://") || target.starts_with("http://")) {
        return;
    }

    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(target).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(target).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(target).spawn();
}

#[tauri::command]
fn restart_bridge(app: tauri::AppHandle) {
    logging::info("bridge dimulai ulang dari halaman log");
    app.restart();
}

fn clean_download_dir(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if entry.file_name() == std::ffi::OsStr::new(logging::LOG_FILE_NAME) {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            let _ = std::fs::remove_dir_all(&path);
        } else {
            let _ = std::fs::remove_file(&path);
        }
    }
}
