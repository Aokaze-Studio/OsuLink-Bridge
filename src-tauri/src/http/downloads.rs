/*
 * GNU Affero General Public License v3.0
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

use std::{
    io::{Read, Write},
    net::SocketAddr,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use axum::{
    Json,
    extract::{ConnectInfo, Path as AxumPath, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use serde_json::json;

use super::server::{authorized, unauthorized};
use crate::{
    AppState, DownloadJob, StartDownload,
    env::{
        ALLOWED_SOURCE_HOSTS, CATBOY_HOST, CATBOY_REFERER, HTTPS_PREFIX, NERINYAN_HOST,
        NERINYAN_REFERER, USER_AGENT,
    },
    game::launch_game,
    random_hex,
};

fn host_of(url: &str) -> Option<&str> {
    let rest = url.split("//").nth(1)?;
    Some(rest.split('/').next()?.split(':').next()?)
}

fn is_allowed_source(url: &str) -> bool {
    if !url.starts_with(HTTPS_PREFIX) {
        return false;
    }
    host_of(url)
        .map(|host| {
            ALLOWED_SOURCE_HOSTS
                .iter()
                .any(|allowed| host.eq_ignore_ascii_case(allowed))
        })
        .unwrap_or(false)
}

pub(crate) async fn start_download(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<StartDownload>,
) -> Response {
    if !authorized(&state, &headers, peer) {
        return unauthorized();
    }
    if !is_allowed_source(&body.download_url) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "download_url is not an allowed mirror" })),
        )
            .into_response();
    }

    let mut urls = vec![body.download_url.clone()];
    urls.extend(
        body.fallback_urls
            .iter()
            .filter(|url| is_allowed_source(url))
            .cloned(),
    );

    let id = random_hex(8);
    let job = DownloadJob {
        id: id.clone(),
        status: "downloading".to_string(),
        progress: 0.0,
        downloaded_bytes: 0,
        total_bytes: 0,
        error: None,
        file_name: None,
        import_status: "none".to_string(),
        created_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0),
        beatmapset_id: body.beatmapset_id,
        beatmap_id: body.beatmap_id,
        mode: body.mode.clone(),
        title: body.title.clone(),
        artist: body.artist.clone(),
        kind: body
            .kind
            .clone()
            .unwrap_or_else(|| "beatmap".to_string()),
    };

    state
        .downloads
        .lock()
        .unwrap()
        .insert(id.clone(), job.clone());
    let task_state = state.clone();
    let task_id = id.clone();
    tauri::async_runtime::spawn(async move {
        run_download(task_state, task_id, urls).await;
    });

    (StatusCode::CREATED, Json(job)).into_response()
}

async fn run_download(state: AppState, id: String, urls: Vec<String>) {
    let task_state = state.clone();
    let task_id = id.clone();
    let result =
        tokio::task::spawn_blocking(move || download_to_disk_sync(&task_state, &task_id, &urls))
            .await
            .unwrap_or_else(|err| Err(format!("download task failed: {err}")));

    let mut map = state.downloads.lock().unwrap();
    if let Some(job) = map.get_mut(&id) {
        match result {
            Ok((path, bytes)) => {
                job.status = "ready".to_string();
                job.progress = 1.0;
                job.downloaded_bytes = bytes;
                if job.total_bytes == 0 {
                    job.total_bytes = bytes;
                }
                job.file_name = path.file_name().map(|n| n.to_string_lossy().to_string());
                job.error = None;
            }
            Err(err) => {
                job.status = "error".to_string();
                job.error = Some(err);
            }
        }
    }
}

fn referer_for(url: &str) -> Option<&'static str> {
    if url.contains(CATBOY_HOST) {
        Some(CATBOY_REFERER)
    } else if url.contains(NERINYAN_HOST) {
        Some(NERINYAN_REFERER)
    } else {
        None
    }
}

fn mirror_name(url: &str) -> &str {
    url.split("//")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or(url)
}

fn download_to_disk_sync(
    state: &AppState,
    id: &str,
    urls: &[String],
) -> Result<(PathBuf, u64), String> {
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(None)
            .timeout_connect(Some(std::time::Duration::from_secs(20)))
            .build(),
    );

    let mut failures: Vec<String> = Vec::new();
    for url in urls {
        if let Some(job) = state.downloads.lock().unwrap().get_mut(id) {
            job.total_bytes = 0;
            job.downloaded_bytes = 0;
            job.progress = 0.0;
        }
        match download_once(&agent, state, id, url) {
            Ok(done) => return Ok(done),
            Err(err) => failures.push(format!("{}: {err}", mirror_name(url))),
        }
    }

    if failures.is_empty() {
        return Err("no download source provided".to_string());
    }
    Err(format!(
        "all {} mirror(s) failed — {}",
        failures.len(),
        failures.join(" | ")
    ))
}

fn download_once(
    agent: &ureq::Agent,
    state: &AppState,
    id: &str,
    url: &str,
) -> Result<(PathBuf, u64), String> {
    let mut request = agent.get(url).header("User-Agent", USER_AGENT);
    if let Some(referer) = referer_for(url) {
        request = request.header("Referer", referer);
    }

    let mut response = request.call().map_err(|e| format!("request failed: {e}"))?;

    let status = response.status();
    if !status.is_success() {
        return Err(format!("HTTP {}", status.as_u16()));
    }

    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(0);
    if let Some(job) = state.downloads.lock().unwrap().get_mut(id) {
        job.total_bytes = total;
    }

    let dir = &state.download_dir;
    std::fs::create_dir_all(dir).map_err(|e| format!("create temp dir: {e}"))?;
    let extension = state
        .downloads
        .lock()
        .unwrap()
        .get(id)
        .map(|job| if job.kind == "skin" { "osk" } else { "osz" })
        .unwrap_or("osz");
    let path = dir.join(format!("{id}.{extension}"));
    let mut file = std::fs::File::create(&path).map_err(|e| format!("create file: {e}"))?;

    let mut reader = response.body_mut().as_reader();
    let mut buffer = [0u8; 64 * 1024];
    let mut downloaded: u64 = 0;
    let mut last_emit = 0u64;

    loop {
        let read = match reader.read(&mut buffer) {
            Ok(n) => n,
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                return Err(format!("read chunk: {e}"));
            }
        };
        if read == 0 {
            break;
        }
        if let Err(e) = file.write_all(&buffer[..read]) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(format!("write file: {e}"));
        }
        downloaded += read as u64;

        if downloaded - last_emit >= 64 * 1024 || (total > 0 && downloaded >= total) {
            last_emit = downloaded;
            if let Some(job) = state.downloads.lock().unwrap().get_mut(id) {
                job.downloaded_bytes = downloaded;
                if job.total_bytes > 0 {
                    job.progress = (downloaded as f64 / job.total_bytes as f64).clamp(0.0, 1.0);
                }
            }
        }
    }

    if let Err(e) = file.flush() {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(format!("flush file: {e}"));
    }
    drop(file);
    if downloaded == 0 {
        let _ = std::fs::remove_file(&path);
        return Err("mirror returned an empty file".to_string());
    }

    Ok((path, downloaded))
}

pub(crate) async fn get_download(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !authorized(&state, &headers, peer) {
        return unauthorized();
    }
    let map = state.downloads.lock().unwrap();
    match map.get(&id) {
        Some(job) => Json(job.clone()).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "job not found" })),
        )
            .into_response(),
    }
}

pub(crate) async fn import_download_http(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> Response {
    if !authorized(&state, &headers, peer) {
        return unauthorized();
    }

    let job = {
        let mut map = state.downloads.lock().unwrap();
        match map.get_mut(&id) {
            Some(job) => {
                if job.status != "ready" {
                    return (
                        StatusCode::CONFLICT,
                        Json(json!({ "error": "download is not ready" })),
                    )
                        .into_response();
                }
                job.clone()
            }
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": "job not found" })),
                )
                    .into_response();
            }
        }
    };

    let file_name = match &job.file_name {
        Some(name) => name.clone(),
        None => {
            return (
                StatusCode::CONFLICT,
                Json(json!({ "error": "download file name missing" })),
            )
                .into_response();
        }
    };
    let path = state.download_dir.join(file_name);

    let import = tokio::task::spawn_blocking(move || launch_game(&path)).await;
    let outcome = match import {
        Ok(Ok(message)) => Ok(message),
        Ok(Err(err)) => Err(err),
        Err(err) => Err(format!("import task failed: {err}")),
    };

    let mut map = state.downloads.lock().unwrap();
    match outcome {
        Ok(message) => {
            map.remove(&id);
            Json(json!({ "ok": true, "message": message })).into_response()
        }
        Err(err) => {
            if let Some(job) = map.get_mut(&id) {
                job.import_status = format!("error: {err}");
            }
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "ok": false, "error": err })),
            )
                .into_response()
        }
    }
}

#[tauri::command]
pub(crate) fn list_downloads(state: tauri::State<'_, AppState>) -> Vec<DownloadJob> {
    let map = state.downloads.lock().unwrap();
    let mut jobs: Vec<DownloadJob> = map.values().cloned().collect();
    jobs.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    jobs
}

#[tauri::command]
pub(crate) async fn import_download(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let state = state.inner().clone();
    let job = {
        let map = state.downloads.lock().unwrap();
        map.get(&id).cloned().ok_or("job not found")?
    };
    if job.status != "ready" {
        return Err("download is not ready".to_string());
    }
    let file_name = job.file_name.clone().ok_or("download file name missing")?;
    let path = state.download_dir.join(file_name);

    let result = tokio::task::spawn_blocking(move || launch_game(&path))
        .await
        .map_err(|err| format!("import task failed: {err}"))?;
    match result {
        Ok(message) => {
            state.downloads.lock().unwrap().remove(&id);
            Ok(message)
        }
        Err(err) => {
            if let Some(job) = state.downloads.lock().unwrap().get_mut(&id) {
                job.import_status = format!("error: {err}");
            }
            Err(err)
        }
    }
}
