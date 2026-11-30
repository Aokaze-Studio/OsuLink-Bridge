/*
 * MIT License
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

pub(crate) const APP_NAME: &str = "OsuLink Bridge";
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const USER_AGENT: &str = concat!("OsuLink-Bridge/", env!("CARGO_PKG_VERSION"));

pub(crate) const DEFAULT_HTTP_PORT: u16 = 47821;
pub(crate) const LINK_PORT: u16 = 47822;
pub(crate) const LINK_VERSION: u32 = 1;
pub(crate) const MAX_PACKET_BYTES: usize = 128 * 1024;
pub(crate) const PAIRING_TIMEOUT_SECS: u64 = 90;
pub(crate) const MAX_CLOCK_SKEW_SECS: u64 = 30 * 60;
pub(crate) const HIDDEN_ARG: &str = "--hidden";
pub(crate) const LOOPBACK_HOST: &str = "127.0.0.1";

pub(crate) const DOWNLOAD_DIR_NAME: &str = "osulink";
pub(crate) const TOKEN_FILE: &str = "bridge-token.txt";

#[cfg(target_os = "linux")]
pub(crate) const AUTOSTART_DESKTOP_FILE: &str = "net.aokaze.osulink.bridge.desktop";
pub(crate) const LINK_IDENTITY_FILE: &str = "link-identity.json";
pub(crate) const LINK_CERT_FILE: &str = "link-cert.der";
pub(crate) const LINK_KEY_FILE: &str = "link-key.der";
pub(crate) const LINK_TRUSTED_FILE: &str = "link-trusted.json";
pub(crate) const LINK_PIN_FILE: &str = "link-pin.txt";

pub(crate) const COMPUTER_NAME_ENV: &str = "COMPUTERNAME";
pub(crate) const HOSTNAME_ENV: &str = "HOSTNAME";
pub(crate) const GAME_PATH_ENV: &str = "OSULINK_GAME_PATH";
pub(crate) const LEGACY_GAME_PATH_ENV: &str = "OSULINK_LAZER_PATH";
#[cfg(target_os = "windows")]
pub(crate) const LOCAL_APP_DATA_ENV: &str = "LOCALAPPDATA";
#[cfg(target_os = "windows")]
pub(crate) const PROGRAM_FILES_ENV: &str = "PROGRAMFILES";
#[cfg(target_os = "linux")]
pub(crate) const HOME_ENV: &str = "HOME";
#[cfg(target_os = "linux")]
pub(crate) const PATH_ENV: &str = "PATH";

pub(crate) const HTTPS_PREFIX: &str = "https://";
pub(crate) const ALLOWED_SOURCE_HOSTS: &[&str] = &[
    "osu.direct",
    "storage.osu.direct",
    "catboy.best",
    "api.nerinyan.moe",
    "dl.nerinyan.moe",
    "osu.ppy.sh",
    "storage.ppy.sh",
    "dl.issou.best",
    "cdn.osuskins.org",
    "osuskins.org",
];
pub(crate) const CATBOY_HOST: &str = "catboy.best";
pub(crate) const NERINYAN_HOST: &str = "nerinyan.moe";
pub(crate) const CATBOY_REFERER: &str = "https://catboy.best/";
pub(crate) const NERINYAN_REFERER: &str = "https://api.nerinyan.moe/";
