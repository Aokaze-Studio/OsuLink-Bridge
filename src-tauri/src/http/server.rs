/*
 * GNU Affero General Public License v3.0
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::net::{IpAddr, SocketAddr};

use axum::{
    Json, Router,
    extract::{ConnectInfo, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::json;

use super::downloads::{get_download, import_download_http, start_download};
use crate::{AppState, env::VERSION, logging};

pub(crate) fn is_lan(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
        IpAddr::V6(v6) => {
            v6.is_loopback()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (left, right) in a.iter().zip(b.iter()) {
        diff |= left ^ right;
    }
    diff == 0
}

pub(crate) fn authorized(state: &AppState, headers: &HeaderMap, peer: SocketAddr) -> bool {
    if !is_lan(peer.ip()) {
        return false;
    }
    let expected = format!("Bearer {}", state.token);
    let provided = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        return false;
    }
    let device_id = headers
        .get("x-osulink-device")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    state.link.is_trusted(device_id)
}

pub(crate) fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "invalid token" })),
    )
        .into_response()
}

async fn ping(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    if !authorized(&state, &headers, peer) {
        return unauthorized();
    }
    Json(json!({
        "ok": true,
        "name": state.name,
        "version": VERSION,
        "os": std::env::consts::OS,
    }))
    .into_response()
}

pub(crate) async fn serve(state: AppState) {
    let app = Router::new()
        .route("/api/v1/ping", get(ping))
        .route("/api/v1/downloads", post(start_download))
        .route("/api/v1/downloads/{id}", get(get_download))
        .route("/api/v1/downloads/{id}/import", post(import_download_http))
        .with_state(state.clone());

    let addr = SocketAddr::from(([0, 0, 0, 0], state.port));
    match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => {
            if let Err(err) = axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .await
            {
                logging::error(format!("server bridge berhenti: {err}"));
            }
        }
        Err(err) => {
            logging::crash(format!(
                "server bridge tidak dapat memakai port {}: {err}. Tutup aplikasi yang \
                 memakainya atau ubah DEFAULT_HTTP_PORT.",
                state.port
            ));
        }
    }
}
