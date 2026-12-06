/*
 * GNU Affero General Public License v3.0
 * Copyright (c) 2026 Zhyllan Fyllah (Jirankun) - Aokaze Studio
 */

const { invoke } = window.__TAURI__.core;

const logView = document.getElementById("log");
const skipButton = document.getElementById("skip");
const copyButton = document.getElementById("copy");

const canSkip = new URLSearchParams(window.location.search).get("skip") === "1";
if (canSkip) skipButton.hidden = false;

let copyTimer = null;

function levelClass(line) {
    if (line.includes("[GAGAL]") || line.includes("[GALAT]") || line.includes("[ERROR]")) return "is-error";
    if (line.includes("[PERINGATAN]") || line.includes("[WARN]")) return "is-warn";
    return "";
}

function render(text) {
    logView.textContent = "";
    const rows = text.split(/\r?\n/);
    while (rows.length && rows[rows.length - 1] === "") rows.pop();
    if (!rows.length) rows.push("[--:--:--] [INFORMASI] Belum ada catatan log.");
    for (const line of rows) {
        const row = document.createElement("div");
        const tone = levelClass(line);
        row.className = tone ? `line ${tone}` : "line";
        row.textContent = line;
        logView.appendChild(row);
    }
    logView.scrollTop = logView.scrollHeight;
}

async function readLog() {
    try {
        render(await invoke("bridge_log_text"));
    } catch (error) {
        render("[--:--:--] [GALAT] Catatan log tidak dapat dibaca.");
    }
}

skipButton.addEventListener("click", () => {
    skipButton.disabled = true;
    copyButton.disabled = true;
    window.location.replace("index.html");
});

copyButton.addEventListener("click", async () => {
    let text = "";
    try {
        text = await invoke("bridge_log_text");
    } catch (error) {
        text = logView.textContent;
    }
    try {
        await navigator.clipboard.writeText(text);
    } catch (error) {
        const area = document.createElement("textarea");
        area.value = text;
        area.setAttribute("readonly", "");
        area.style.position = "fixed";
        area.style.opacity = "0";
        document.body.appendChild(area);
        area.select();
        document.execCommand("copy");
        area.remove();
    }
    window.clearTimeout(copyTimer);
    copyButton.textContent = "Log berhasil disalin";
    copyTimer = window.setTimeout(() => {
        copyButton.textContent = "Salin log";
    }, 1600);
});

window.addEventListener("DOMContentLoaded", readLog);
