/*
 * MIT License
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::{
    collections::HashMap,
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rcgen::{CertifiedKey, generate_simple_self_signed};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::{TcpListener, TcpStream, UdpSocket},
    sync::oneshot,
};
use tokio_rustls::TlsAcceptor;

use crate::env::{
    LINK_CERT_FILE, LINK_IDENTITY_FILE, LINK_KEY_FILE, LINK_PIN_FILE, LINK_PORT, LINK_TRUSTED_FILE,
    LINK_VERSION, MAX_CLOCK_SKEW_SECS, MAX_PACKET_BYTES, PAIRING_TIMEOUT_SECS,
};

#[derive(Clone)]
pub struct BridgeConfig {
    pub host: String,
    pub port: u16,
    pub token: String,
    pub name: String,
    pub version: String,
}

#[derive(Clone, Serialize)]
pub struct TrustedView {
    pub device_id: String,
    pub device_name: String,
    pub paired_at: u64,
    pub last_seen: u64,
}

#[derive(Clone, Serialize)]
pub struct PendingView {
    pub request_id: String,
    pub device_id: String,
    pub device_name: String,
    pub expires_in: u64,
}

#[derive(Clone, Serialize)]
pub struct LinkInfo {
    pub device_id: String,
    pub device_name: String,
    pub port: u16,

    pub pin: String,
    pub running: bool,
    pub error: Option<String>,

    pub vpn: Option<String>,
    pub trusted: Vec<TrustedView>,
    pub pending: Vec<PendingView>,
}

#[derive(Clone, Serialize, Deserialize)]
struct TrustedDevice {
    device_id: String,
    device_name: String,
    link_token: String,
    paired_at: u64,
    last_seen: u64,
}

struct Identity {
    device_id: String,
    name: String,
    cert_der: Vec<u8>,
    fingerprint: String,
}

struct PendingPair {
    device_id: String,
    device_name: String,
    created_at: u64,
    decision: Option<oneshot::Sender<bool>>,
}

pub struct LinkState {
    identity: Identity,
    tls: Arc<rustls::ServerConfig>,
    bridge: BridgeConfig,
    pin: String,
    data_dir: PathBuf,
    trusted: Mutex<HashMap<String, TrustedDevice>>,
    pending: Mutex<HashMap<String, PendingPair>>,
    running: AtomicBool,
    last_error: Mutex<Option<String>>,
    app: Mutex<Option<tauri::AppHandle>>,
    language: Mutex<String>,
}

impl LinkState {
    pub fn new(data_dir: &Path, bridge: BridgeConfig) -> Result<Arc<Self>, String> {
        let _ = rustls::crypto::ring::default_provider().install_default();

        std::fs::create_dir_all(data_dir).map_err(|e| format!("create link dir: {e}"))?;
        let identity = load_identity(data_dir, &bridge.name)?;
        let pin = load_pin(data_dir);
        let key_der = std::fs::read(data_dir.join(LINK_KEY_FILE))
            .map_err(|e| format!("read link key: {e}"))?;

        let certs = vec![CertificateDer::from(identity.cert_der.clone())];
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));
        let tls = rustls::ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .map_err(|e| format!("build TLS config: {e}"))?;

        Ok(Arc::new(Self {
            identity,
            tls: Arc::new(tls),
            bridge,
            pin,
            data_dir: data_dir.to_path_buf(),
            trusted: Mutex::new(load_trusted(data_dir)),
            pending: Mutex::new(HashMap::new()),
            running: AtomicBool::new(false),
            last_error: Mutex::new(None),
            app: Mutex::new(None),
            language: Mutex::new("id".to_string()),
        }))
    }

    pub fn set_app_handle(&self, app: tauri::AppHandle) {
        *self.app.lock().unwrap() = Some(app);
    }

    pub fn set_language(&self, language: &str) {
        let next = match language {
            "en" | "ja" => language,
            _ => "id",
        };
        *self.language.lock().unwrap() = next.to_string();

        if let Some(app) = self.app.lock().unwrap().clone() {
            crate::refresh_tray_menu(&app, next);
        }
    }

    fn notify_pair_request(&self, device_name: &str) {
        let app = self.app.lock().unwrap().clone();
        let Some(app) = app else { return };
        use tauri_plugin_notification::NotificationExt;

        let language = self.language.lock().unwrap().clone();
        let (title, body) = notification_text(&language, device_name);

        let _ = app
            .notification()
            .builder()
            .title(title)
            .body(body)
            .show();
    }

    async fn send_pair_accepted<W>(&self, writer: &mut W, link_token: &str) -> Result<(), String>
    where
        W: tokio::io::AsyncWrite + Unpin,
    {
        send_packet(
            writer,
            &json!({
                "type": "osulink.pair.response",
                "version": LINK_VERSION,
                "body": { "accepted": true }
            }),
        )
        .await?;
        send_packet(
            writer,
            &json!({
                "type": "osulink.bridge",
                "version": LINK_VERSION,
                "body": {
                    "apiVersion": 1,
                    "deviceId": self.identity.device_id,
                    "deviceName": self.identity.name,
                    "fingerprint": self.identity.fingerprint,
                    "host": self.bridge.host,
                    "port": self.bridge.port,
                    "token": self.bridge.token,
                    "linkToken": link_token,
                    "name": self.bridge.name,
                    "version": self.bridge.version,
                    "os": std::env::consts::OS,
                }
            }),
        )
        .await
    }

    pub fn snapshot(&self) -> LinkInfo {
        let now = now_secs();
        let trusted = {
            let map = self.trusted.lock().unwrap();
            let mut items: Vec<_> = map
                .values()
                .map(|device| TrustedView {
                    device_id: device.device_id.clone(),
                    device_name: device.device_name.clone(),
                    paired_at: device.paired_at,
                    last_seen: device.last_seen,
                })
                .collect();
            items.sort_by(|a, b| b.last_seen.cmp(&a.last_seen));
            items
        };
        let pending = {
            let mut map = self.pending.lock().unwrap();
            map.retain(|_, request| now.saturating_sub(request.created_at) < PAIRING_TIMEOUT_SECS);
            map.iter()
                .map(|(id, request)| PendingView {
                    request_id: id.clone(),
                    device_id: request.device_id.clone(),
                    device_name: request.device_name.clone(),
                    expires_in: PAIRING_TIMEOUT_SECS
                        .saturating_sub(now.saturating_sub(request.created_at)),
                })
                .collect()
        };

        LinkInfo {
            device_id: self.identity.device_id.clone(),
            device_name: self.identity.name.clone(),
            port: LINK_PORT,
            pin: self.pin.clone(),
            running: self.running.load(Ordering::Relaxed),
            error: self.last_error.lock().unwrap().clone(),
            vpn: vpn_interface(),
            trusted,
            pending,
        }
    }

    pub fn decide_pairing(&self, request_id: &str, accept: bool) -> bool {
        let sender = {
            let mut map = self.pending.lock().unwrap();
            match map.get_mut(request_id) {
                Some(request) => request.decision.take(),
                None => None,
            }
        };
        match sender {
            Some(tx) => tx.send(accept).is_ok(),
            None => false,
        }
    }

    pub fn unpair(&self, device_id: &str) -> bool {
        let removed = {
            let mut map = self.trusted.lock().unwrap();
            map.remove(device_id).is_some()
        };
        if removed {
            self.persist_trusted();
        }
        removed
    }

    pub fn is_trusted(&self, device_id: &str) -> bool {

        let device_id = device_id.trim();
        if device_id.is_empty() {
            return false;
        }
        let map = self.trusted.lock().unwrap();
        map.contains_key(device_id)
    }

    fn persist_trusted(&self) {
        let devices: Vec<_> = {
            let map = self.trusted.lock().unwrap();
            map.values().cloned().collect()
        };
        match serde_json::to_vec_pretty(&devices) {
            Ok(bytes) => {
                if let Err(err) = std::fs::write(self.data_dir.join(LINK_TRUSTED_FILE), bytes) {
                    eprintln!("OsuLink: could not save trusted devices: {err}");
                }
            }
            Err(err) => eprintln!("OsuLink: could not serialise trusted devices: {err}"),
        }
    }

    fn identity_packet(&self) -> Value {
        json!({
            "type": "osulink.identity",
            "version": LINK_VERSION,
            "body": {
                "deviceId": self.identity.device_id,
                "deviceName": self.identity.name,
                "deviceType": "desktop",
                "protocolVersion": LINK_VERSION,
                "tcpPort": LINK_PORT,
                "bridgeName": self.bridge.name,
                "bridgeVersion": self.bridge.version,
                "os": std::env::consts::OS,
                "fingerprint": self.identity.fingerprint,
            }
        })
    }

    pub async fn discover(self: Arc<Self>) {
        let socket = match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, LINK_PORT)).await {
            Ok(socket) => socket,
            Err(err) => {
                self.set_error(format!("discovery port {LINK_PORT} unavailable: {err}"));
                return;
            }
        };
        let _ = socket.set_broadcast(true);

        let packet = self.identity_packet().to_string();
        let mut ticker = tokio::time::interval(Duration::from_secs(3));
        let mut buffer = vec![0u8; 64 * 1024];

        loop {
            tokio::select! {
                _ = ticker.tick() => {
                    let _ = socket.send_to(packet.as_bytes(), SocketAddr::from((Ipv4Addr::BROADCAST, LINK_PORT))).await;

                    if let Ok(ip) = self.bridge.host.parse::<Ipv4Addr>() {
                        let octets = ip.octets();
                        let subnet = Ipv4Addr::new(octets[0], octets[1], octets[2], 255);
                        let _ = socket.send_to(packet.as_bytes(), SocketAddr::from((subnet, LINK_PORT))).await;
                    }
                }
                received = socket.recv_from(&mut buffer) => {
                    let Ok((len, peer)) = received else { continue };
                    let Ok(message) = serde_json::from_slice::<Value>(&buffer[..len]) else { continue };
                    let kind = message.get("type").and_then(Value::as_str).unwrap_or_default();
                    if kind == "osulink.discover" {
                        let _ = socket.send_to(packet.as_bytes(), peer).await;
                    }
                }
            }
        }
    }

    pub async fn serve(self: Arc<Self>) {
        let listener = match TcpListener::bind((Ipv4Addr::UNSPECIFIED, LINK_PORT)).await {
            Ok(listener) => listener,
            Err(err) => {
                self.set_error(format!("link port {LINK_PORT} unavailable: {err}"));
                return;
            }
        };
        self.running.store(true, Ordering::Relaxed);
        self.last_error.lock().unwrap().take();
        eprintln!("OsuLink: link listening on {LINK_PORT}");

        loop {
            match listener.accept().await {
                Ok((stream, peer)) => {
                    let state = self.clone();
                    tokio::spawn(async move {
                        if let Err(err) = state.handle(stream, peer).await {
                            eprintln!("OsuLink: link session {peer} ended: {err}");
                        }
                    });
                }
                Err(err) => {
                    self.set_error(format!("link accept failed: {err}"));
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
            }
        }
    }

    fn set_error(&self, message: String) {
        eprintln!("OsuLink: {message}");
        *self.last_error.lock().unwrap() = Some(message);
    }

    async fn handle(self: Arc<Self>, stream: TcpStream, _peer: SocketAddr) -> Result<(), String> {
        let acceptor = TlsAcceptor::from(self.tls.clone());
        let tls = acceptor
            .accept(stream)
            .await
            .map_err(|e| format!("TLS handshake: {e}"))?;

        let (reader, mut writer) = tokio::io::split(tls);
        let mut reader = BufReader::with_capacity(16 * 1024, reader);
        let mut session_device: Option<String> = None;

        loop {
            let packet = match read_packet(&mut reader).await? {
                Some(packet) => packet,
                None => return Ok(()),
            };
            let kind = packet
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            let body = packet.get("body").cloned().unwrap_or_else(|| json!({}));

            match kind.as_str() {
                "osulink.hello" => {
                    let device_id = text(&body, "deviceId");
                    if device_id.is_empty() {
                        return Err("hello without deviceId".to_string());
                    }
                    let target = text(&body, "targetDeviceId");
                    if !target.is_empty() && target != self.identity.device_id {
                        return Err("hello addressed to another device".to_string());
                    }

                    let token = text(&body, "linkToken");
                    let paired = {
                        let mut map = self.trusted.lock().unwrap();
                        match map.get_mut(&device_id) {
                            Some(device) if !token.is_empty() && device.link_token == token => {
                                device.last_seen = now_secs();
                                if !text(&body, "deviceName").is_empty() {
                                    device.device_name = text(&body, "deviceName");
                                }
                                true
                            }
                            _ => false,
                        }
                    };
                    session_device = Some(device_id.clone());

                    send_packet(
                        &mut writer,
                        &json!({
                            "type": "osulink.hello",
                            "version": LINK_VERSION,
                            "body": {
                                "deviceId": self.identity.device_id,
                                "deviceName": self.identity.name,
                                "deviceType": "desktop",
                                "protocolVersion": LINK_VERSION,
                                "fingerprint": self.identity.fingerprint,
                                "paired": paired,
                                "bridgeName": self.bridge.name,
                                "bridgeVersion": self.bridge.version,
                                "os": std::env::consts::OS,
                            }
                        }),
                    )
                    .await?;
                }
                "osulink.pair.request" => {
                    let device_id = text(&body, "deviceId");
                    let device_name = text(&body, "deviceName");
                    let nonce = text(&body, "nonce");
                    let timestamp = text(&body, "timestamp");
                    if device_id.is_empty() || nonce.is_empty() {
                        send_error(&mut writer, "pairing request is missing deviceId or nonce")
                            .await?;
                        continue;
                    }
                    let Ok(stamp) = timestamp.parse::<u64>() else {
                        send_error(&mut writer, "invalid pairing timestamp").await?;
                        continue;
                    };
                    let now = now_secs();
                    if now.abs_diff(stamp) > MAX_CLOCK_SKEW_SECS {
                        send_error(&mut writer, "pairing timestamp is out of date").await?;
                        continue;
                    }

                    let code = text(&body, "code");

                    if code.is_empty() || code != self.pin {
                        send_error_code(
                            &mut writer,
                            "bad_pin",
                            "Kode pairing salah. Periksa kode 5 digit di PC.",
                        )
                        .await?;
                        continue;
                    }

                    let known_token = {
                        let mut map = self.trusted.lock().unwrap();
                        map.get_mut(&device_id).map(|device| {
                            device.last_seen = now_secs();
                            if !device_name.is_empty() {
                                device.device_name = device_name.clone();
                            }
                            device.link_token.clone()
                        })
                    };
                    if let Some(link_token) = known_token {
                        self.persist_trusted();
                        session_device = Some(device_id.clone());
                        self.send_pair_accepted(&mut writer, &link_token).await?;
                        continue;
                    }

                    let request_id = crate::random_hex(8);
                    let (tx, rx) = oneshot::channel();
                    let is_new = {
                        let mut map = self.pending.lock().unwrap();

                        let is_new = !map.values().any(|request| request.device_id == device_id);
                        map.retain(|_, request| request.device_id != device_id);
                        map.insert(
                            request_id.clone(),
                            PendingPair {
                                device_id: device_id.clone(),
                                device_name: device_name.clone(),
                                created_at: now,
                                decision: Some(tx),
                            },
                        );
                        is_new
                    };
                    if is_new {
                        self.notify_pair_request(&device_name);
                    }

                    send_packet(
                        &mut writer,
                        &json!({
                            "type": "osulink.pair.pending",
                            "version": LINK_VERSION,
                            "body": {
                                "requestId": request_id,
                                "deviceName": self.identity.name,
                                "expiresIn": PAIRING_TIMEOUT_SECS,
                            }
                        }),
                    )
                    .await?;

                    let decision = tokio::select! {
                        result = tokio::time::timeout(
                            Duration::from_secs(PAIRING_TIMEOUT_SECS),
                            rx,
                        ) => result.ok().and_then(Result::ok).unwrap_or(false),
                        _ = reader.fill_buf() => false,
                    };

                    self.pending.lock().unwrap().remove(&request_id);

                    if !decision {
                        send_packet(
                            &mut writer,
                            &json!({
                                "type": "osulink.pair.response",
                                "version": LINK_VERSION,
                                "body": { "accepted": false }
                            }),
                        )
                        .await?;
                        continue;
                    }

                    let link_token = crate::random_hex(24);
                    {
                        let mut map = self.trusted.lock().unwrap();
                        map.insert(
                            device_id.clone(),
                            TrustedDevice {
                                device_id: device_id.clone(),
                                device_name: if device_name.is_empty() {
                                    device_id.clone()
                                } else {
                                    device_name
                                },
                                link_token: link_token.clone(),
                                paired_at: now_secs(),
                                last_seen: now_secs(),
                            },
                        );
                    }
                    self.persist_trusted();
                    session_device = Some(device_id.clone());

                    self.send_pair_accepted(&mut writer, &link_token).await?;
                }
                "osulink.unpair" => {
                    let device_id = session_device.clone().or_else(|| {
                        let claimed = text(&body, "deviceId");
                        (!claimed.is_empty()).then_some(claimed)
                    });
                    let removed = device_id
                        .as_deref()
                        .map(|id| self.unpair(id))
                        .unwrap_or(false);
                    send_packet(
                        &mut writer,
                        &json!({
                            "type": "osulink.unpair.result",
                            "version": LINK_VERSION,
                            "body": { "ok": removed }
                        }),
                    )
                    .await?;
                }
                "osulink.ping" => {
                    send_packet(
                        &mut writer,
                        &json!({
                            "type": "osulink.pong",
                            "version": LINK_VERSION,
                            "body": { "time": now_secs() }
                        }),
                    )
                    .await?;
                }
                other => {
                    send_error(&mut writer, &format!("unsupported packet type: {other}")).await?;
                }
            }
        }
    }
}

fn load_identity(data_dir: &Path, name: &str) -> Result<Identity, String> {
    let id_path = data_dir.join(LINK_IDENTITY_FILE);
    let cert_path = data_dir.join(LINK_CERT_FILE);
    let key_path = data_dir.join(LINK_KEY_FILE);

    let mut device_id = std::fs::read_to_string(&id_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|value| {
            value
                .get("deviceId")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .filter(|id| (32..=38).contains(&id.len()))
        .unwrap_or_default();

    let existing = std::fs::read(&cert_path)
        .ok()
        .zip(std::fs::read(&key_path).ok());

    if device_id.is_empty() || existing.is_none() {
        device_id = crate::random_hex(16);
        let CertifiedKey { cert, key_pair } = generate_simple_self_signed(vec![device_id.clone()])
            .map_err(|e| format!("generate link certificate: {e}"))?;
        std::fs::write(&cert_path, cert.der().as_ref())
            .map_err(|e| format!("write link certificate: {e}"))?;
        std::fs::write(&key_path, key_pair.serialize_der())
            .map_err(|e| format!("write link key: {e}"))?;
        std::fs::write(
            &id_path,
            serde_json::to_vec_pretty(&json!({ "deviceId": device_id }))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("write link identity: {e}"))?;
    }

    let cert_der = std::fs::read(&cert_path).map_err(|e| format!("read link certificate: {e}"))?;
    let fingerprint = hex_digest(&cert_der);

    Ok(Identity {
        device_id,
        name: name.to_string(),
        cert_der,
        fingerprint,
    })
}

fn load_pin(data_dir: &Path) -> String {
    let path = data_dir.join(LINK_PIN_FILE);

    if let Ok(existing) = std::fs::read_to_string(&path) {
        let trimmed = existing.trim();
        if trimmed.len() == 5 && trimmed.chars().all(|c| c.is_ascii_digit()) {
            return trimmed.to_string();
        }
    }

    let value = u32::from_str_radix(&crate::random_hex(4), 16).unwrap_or(0) % 100_000;
    let pin = format!("{value:05}");
    let _ = std::fs::write(path, &pin);
    pin
}

fn load_trusted(data_dir: &Path) -> HashMap<String, TrustedDevice> {
    let raw = match std::fs::read(data_dir.join(LINK_TRUSTED_FILE)) {
        Ok(raw) => raw,
        Err(_) => return HashMap::new(),
    };
    let devices: Vec<TrustedDevice> = serde_json::from_slice(&raw).unwrap_or_default();
    devices
        .into_iter()
        .map(|device| (device.device_id.clone(), device))
        .collect()
}

async fn read_packet<R>(reader: &mut R) -> Result<Option<Value>, String>
where
    R: tokio::io::AsyncBufRead + Unpin,
{
    let mut line = Vec::new();
    let read = reader
        .read_until(b'\n', &mut line)
        .await
        .map_err(|e| format!("read link packet: {e}"))?;
    if read == 0 {
        return Ok(None);
    }
    if line.len() > MAX_PACKET_BYTES {
        return Err("link packet is too large".to_string());
    }
    serde_json::from_slice(&line)
        .map(Some)
        .map_err(|e| format!("invalid link packet: {e}"))
}

async fn send_packet<W>(writer: &mut W, packet: &Value) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    let mut line = serde_json::to_vec(packet).map_err(|e| format!("encode packet: {e}"))?;
    line.push(b'\n');
    writer
        .write_all(&line)
        .await
        .map_err(|e| format!("write link packet: {e}"))?;
    writer
        .flush()
        .await
        .map_err(|e| format!("flush link packet: {e}"))
}

async fn send_error<W>(writer: &mut W, message: &str) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    send_packet(
        writer,
        &json!({
            "type": "osulink.error",
            "version": LINK_VERSION,
            "body": { "message": message }
        }),
    )
    .await
}

async fn send_error_code<W>(writer: &mut W, code: &str, message: &str) -> Result<(), String>
where
    W: tokio::io::AsyncWrite + Unpin,
{
    send_packet(
        writer,
        &json!({
            "type": "osulink.error",
            "version": LINK_VERSION,
            "body": { "code": code, "message": message }
        }),
    )
    .await
}

fn text(body: &Value, key: &str) -> String {
    body.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn hex_digest(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn vpn_interface() -> Option<String> {
    let interfaces = local_ip_address::list_afinet_netifas().ok()?;
    let mut names: Vec<String> = Vec::new();

    for (name, address) in interfaces {
        let lower = name.to_ascii_lowercase();
        if lower == "lo" || lower.starts_with("lo0") {
            continue;
        }
        if lower.contains("teredo")
            || lower.contains("isatap")
            || lower.contains("6to4")
            || lower.starts_with("sit")
            || lower.starts_with("ip6tnl")
            || lower.contains("pseudo-interface")
        {
            continue;
        }

        let looks_vpn = [
            "tun", "tap", "wg", "ppp", "utun", "ipsec", "nordlynx", "proton", "tailscale", "zt",
            "vpn",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
            || lower.contains("vpn")
            || lower.contains("wireguard")
            || lower.contains("tunnel");
        if !looks_vpn {
            continue;
        }

        let private_v4 = match address {
            std::net::IpAddr::V4(v4) => {
                v4.is_private()
                    || (v4.octets()[0] == 100 && (64..=127).contains(&v4.octets()[1]))
            }
            std::net::IpAddr::V6(_) => false,
        };
        if private_v4 && !names.iter().any(|existing| existing.eq_ignore_ascii_case(&name)) {
            names.push(name);
        }
    }

    names.into_iter().next()
}

fn notification_text(language: &str, device_name: &str) -> (String, String) {
    let empty = device_name.trim().is_empty();
    match language {
        "en" => {
            let who = if empty { "A new device" } else { device_name };
            (
                "Connection request".to_string(),
                format!("{who} wants to connect to OsuLink Bridge. Click to open Bridge."),
            )
        }
        "ja" => {
            let who = if empty { "新しいデバイス" } else { device_name };
            (
                "接続リクエスト".to_string(),
                format!("{who} が OsuLink Bridge への接続をリクエストしています。クリックして Bridge を開きます。"),
            )
        }
        _ => {
            let who = if empty { "Perangkat baru" } else { device_name };
            (
                "Permintaan koneksi".to_string(),
                format!("{who} ingin terhubung ke OsuLink Bridge. Klik untuk membuka Bridge."),
            )
        }
    }
}
