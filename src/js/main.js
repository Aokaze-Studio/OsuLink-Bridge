const { invoke } = window.__TAURI__.core;

const $ = (selector) => document.querySelector(selector);
const $$ = (selector) => Array.from(document.querySelectorAll(selector));

const app = $("#app");
const tabs = $(".tabs");
const loadingScreen = $("#loading-screen");
const toast = $("#toast");
const settingsDialog = $("#settings-dialog");
const autostart = $("#autostart");
const autostartStatus = $("#autostart-status");
const languageSelect = $("#language");
const vpnCard = $("#vpn-card");

const state = { link: null, tab: "pair" };
const rendered = { trusted: "", pendingStructure: "" };

const LANGUAGE_STORAGE_KEY = "osulink.bridge.language";
const DEFAULT_LANGUAGE = "id";
const LANGUAGES = {
    id: "indonesia.json",
    en: "english-us.json",
    ja: "japan.json",
};

const LANGUAGE_TAGS = {
    id: "id",
    en: "en-US",
    ja: "ja",
};

let pollTimer = null;
let toastTimer = null;
let autostartTimer = null;
let panelAnimationTimer = null;
let pendingUnpair = null;
let vpnNoticeShown = false;
let translations = {};
let currentLanguage = DEFAULT_LANGUAGE;

function lookup(key) {
    return key.split(".").reduce(
        (value, part) => (value && typeof value === "object" ? value[part] : undefined),
        translations,
    );
}

function t(key, vars = {}) {
    const value = lookup(key);
    const text = typeof value === "string" ? value : key;
    return text.replace(/\{(\w+)\}/g, (_, name) => (vars[name] ?? `{${name}}`));
}

function applyTranslation(element) {
    const textKey = element.dataset.i18n;
    if (textKey) element.textContent = t(textKey);

    const htmlKey = element.dataset.i18nHtml;
    if (htmlKey) element.innerHTML = t(htmlKey);

    const ariaKey = element.dataset.i18nAriaLabel;
    if (ariaKey) element.setAttribute("aria-label", t(ariaKey));

    const titleKey = element.dataset.i18nTitle;
    if (titleKey) element.setAttribute("title", t(titleKey));
}

function applyTranslations() {
    document.documentElement.lang = LANGUAGE_TAGS[currentLanguage] ?? currentLanguage;
    $$("[data-i18n], [data-i18n-html], [data-i18n-aria-label], [data-i18n-title]").forEach(
        applyTranslation,
    );
    if (languageSelect) languageSelect.value = currentLanguage;
}

function isSupportedLanguage(language) {
    return Object.prototype.hasOwnProperty.call(LANGUAGES, language);
}

function systemLanguage() {
    const tag = (navigator.language || "").toLowerCase();
    if (tag.startsWith("id")) return "id";
    if (tag.startsWith("ja")) return "ja";
    if (tag.startsWith("en")) return "en";
    return DEFAULT_LANGUAGE;
}

function initialLanguage() {
    const saved = localStorage.getItem(LANGUAGE_STORAGE_KEY);
    return isSupportedLanguage(saved) ? saved : systemLanguage();
}

async function loadLanguage(language, { persist = true } = {}) {
    const next = isSupportedLanguage(language) ? language : DEFAULT_LANGUAGE;

    try {
        const response = await fetch(`i18n/${LANGUAGES[next]}`);
        if (!response.ok) throw new Error(`HTTP ${response.status}`);

        translations = await response.json();
        currentLanguage = next;

        if (persist) localStorage.setItem(LANGUAGE_STORAGE_KEY, next);

        invoke("set_bridge_language", { language: next }).catch(() => {});
        applyTranslations();
        if (pendingUnpair && !$("#confirm-card").hidden) renderUnpairConfirm();
        renderAll();
        window.requestAnimationFrame(moveTabIndicator);
        return true;
    } catch (error) {
        console.error(error);
        if (next !== DEFAULT_LANGUAGE) return loadLanguage(DEFAULT_LANGUAGE, { persist });
        return false;
    }
}

function escapeHtml(value) {
    return String(value ?? "").replace(/[&<>"']/g, (character) => {
        switch (character) {
            case "&":
                return "&amp;";
            case "<":
                return "&lt;";
            case ">":
                return "&gt;";
            case '"':
                return "&quot;";
            default:
                return "&#39;";
        }
    });
}

function formatRelative(timestamp) {
    const seconds = Number(timestamp) || 0;
    if (seconds <= 0) return t("time.justNow");

    const elapsed = Math.max(0, Math.floor(Date.now() / 1000) - seconds);
    if (elapsed < 45) return t("time.justNow");
    if (elapsed < 3600) return t("time.minutesAgo", { count: Math.floor(elapsed / 60) });
    if (elapsed < 86400) return t("time.hoursAgo", { count: Math.floor(elapsed / 3600) });
    return t("time.daysAgo", { count: Math.floor(elapsed / 86400) });
}

function showToast(message, tone = "") {
    window.clearTimeout(toastTimer);
    toast.classList.remove("is-closing");
    toast.textContent = message;
    toast.className = "toast" + (tone ? ` toast-${tone}` : "");
    toast.hidden = false;
    toastTimer = window.setTimeout(() => {
        toast.classList.add("is-closing");
        window.setTimeout(() => {
            toast.hidden = true;
            toast.classList.remove("is-closing");
        }, 120);
    }, 3000);
}

function moveTabIndicator() {
    const activeTab = $(".tab.is-active");
    const activeLabel = activeTab?.querySelector(".tab-label");
    const indicator = $(".tab-indicator");
    if (!(tabs && activeTab && activeLabel && indicator)) return;

    const tabsRect = tabs.getBoundingClientRect();
    const labelRect = activeLabel.getBoundingClientRect();
    indicator.style.width = `${labelRect.width}px`;
    indicator.style.transform = `translateX(${labelRect.left - tabsRect.left}px)`;
}

function animatePanel(panel) {
    if (!panel) return;

    window.clearTimeout(panelAnimationTimer);
    $$(".tab-panel").forEach((element) => element.classList.remove("is-entering"));
    void panel.offsetWidth;
    panel.classList.add("is-entering");
    panelAnimationTimer = window.setTimeout(() => {
        panel.classList.remove("is-entering");
    }, 300);
}

function selectTab(tab, { animate = true } = {}) {
    const next = tab === "devices" ? "devices" : "pair";
    const changed = state.tab !== next;
    state.tab = next;

    $$(".tab").forEach((element) => {
        const active = element.id === `tab-${next}`;
        element.classList.toggle("is-active", active);
        element.setAttribute("aria-selected", String(active));
        element.tabIndex = active ? 0 : -1;
    });

    $("#panel-pair").hidden = next !== "pair";
    $("#panel-devices").hidden = next !== "devices";
    moveTabIndicator();

    // Tab switching tanpa animasi panel.
}

function bindTabs() {
    $("#tab-pair").addEventListener("click", () => selectTab("pair"));
    $("#tab-devices").addEventListener("click", () => selectTab("devices"));
    tabs.addEventListener("keydown", (event) => {
        if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
        event.preventDefault();
        const next = state.tab === "pair" ? "devices" : "pair";
        selectTab(next);
        $(`#tab-${next}`).focus();
    });
}

function renderPin() {
    const pin = state.link?.pin;
    const element = $("#pair-pin");
    if (element) element.textContent = pin || "-----";
}

function trustedMarkup(device) {
    const fallbackName = t("devices.defaultName");
    const rawName = device.device_name || fallbackName;
    const name = escapeHtml(rawName);
    const lastSeen = escapeHtml(t("devices.lastSeen", { time: formatRelative(device.last_seen) }));

    return `
    <div class="device-row" data-device="${escapeHtml(device.device_id)}">
      <div class="device-copy">
        <p class="device-name">${name}</p>
        <p class="device-meta">${lastSeen}</p>
      </div>
      <button class="button button-quiet" type="button" data-unpair="${escapeHtml(device.device_id)}" aria-label="${escapeHtml(t("devices.forgetAria", { name: rawName }))}">
        ${escapeHtml(t("devices.forget"))}
      </button>
    </div>`;
}

function renderTrusted() {
    const trusted = state.link?.trusted ?? [];
    const markup = trusted.length
        ? trusted.map(trustedMarkup).join("")
        : `<p class="empty">${escapeHtml(t("devices.empty"))}</p>`;

    if (rendered.trusted !== markup) {
        $("#trusted-list").innerHTML = markup;
        rendered.trusted = markup;
    }
}

function renderPending() {
    const pending = state.link?.pending ?? [];
    $("#pending-card").hidden = pending.length === 0;

    const structure = `${currentLanguage}:${pending.map((request) => request.request_id).join(",")}`;
    const markup = pending
        .map((request) => {
            const name = `<span class="device-name-highlight">${escapeHtml(
                request.device_name || t("pending.defaultName"),
            )}</span>`;
            return `
      <div class="pair-request" data-request="${escapeHtml(request.request_id)}">
        <div class="pair-request-head">
          <div>
            <p class="device-name">${t("pending.request", { name })}</p>
            <p class="device-meta"></p>
          </div>
        </div>
        <div class="pair-actions">
          <button class="button button-reject" type="button" data-pair-reject="${escapeHtml(request.request_id)}">${escapeHtml(t("pending.reject"))}</button>
          <button class="button button-primary" type="button" data-pair-accept="${escapeHtml(request.request_id)}">${escapeHtml(t("pending.accept"))}</button>
        </div>
      </div>`;
        })
        .join("");

    if (rendered.pendingStructure !== structure) {
        $("#pending-list").innerHTML = markup;
        rendered.pendingStructure = structure;
    }
    pending.forEach((request) => {
        const meta = document.querySelector(
            `[data-request="${CSS.escape(request.request_id)}"] .device-meta`,
        );
        if (meta) {
            meta.textContent = t("pending.expires", { seconds: request.expires_in });
        }
    });
}

function renderAll() {
    renderPin();
    renderTrusted();
    renderPending();
    renderVpnNotice();
}

// VPN di desktop bisa mengubah routing LAN, jadi Bridge tidak terlihat dari HP.
// Tampilkan sekali per sesi, dengan tombol tutup di kanan bawah.
function renderVpnNotice() {
    const vpn = state.link?.vpn;
    if (!vpn || vpnNoticeShown) return;

    vpnNoticeShown = true;
    const message = $("#vpn-message");
    if (message) message.textContent = t("vpn.body", { name: vpn });
    if (vpnCard) vpnCard.hidden = false;
}

function closeVpnNotice() {
    if (vpnCard) vpnCard.hidden = true;
}

async function refreshLink() {
    try {
        state.link = await invoke("link_info");
    } catch (error) {
        console.error(error);
    }
    renderAll();
}

async function poll() {
    if (document.hidden) return;

    try {
        state.link = await invoke("link_info");
        renderAll();
    } catch (error) {
        console.error(error);
    }
}

async function handlePairDecision(requestId, accept) {
    const command = accept ? "pair_accept" : "pair_reject";

    try {
        const result = await invoke(command, { requestId });
        showToast(
            result
                ? t(accept ? "toast.pairAccepted" : "toast.pairRejected")
                : t("toast.pairExpired"),
            result ? "" : "warn",
        );
    } catch (error) {
        console.error(error);
        showToast(t("toast.pairError"), "error");
    }

    await refreshLink();
}

function renderUnpairConfirm() {
    const device = (state.link?.trusted ?? []).find((item) => item.device_id === pendingUnpair);
    const eyebrow = $("#confirm-eyebrow");

    eyebrow.dataset.i18n = "confirm.forgetEyebrow";
    eyebrow.textContent = t("confirm.forgetEyebrow");
    $("#confirm-title").textContent = t("confirm.title");
    $("#confirm-message").textContent = device
        ? t("confirm.message", { name: device.device_name || t("devices.defaultName") })
        : t("confirm.messageGeneric");
    $("#confirm-accept").textContent = t("confirm.accept");
}

function openUnpairConfirm(deviceId) {
    pendingUnpair = deviceId;
    renderUnpairConfirm();
    $("#confirm-card").hidden = false;
    $("#confirm-cancel").focus();
}

function closeUnpairConfirm() {
    const card = $("#confirm-card");
    const overlay = card?.parentElement;
    if (overlay && !card.hidden) {
        overlay.classList.add("is-closing");
        window.setTimeout(() => {
            pendingUnpair = null;
            card.hidden = true;
            overlay.classList.remove("is-closing");
        }, 120);
        return;
    }
    pendingUnpair = null;
    if (card) card.hidden = true;
}

async function handleUnpair(deviceId) {
    try {
        const removed = await invoke("unpair_device", { deviceId });
        showToast(removed ? t("toast.unpairDone") : t("toast.unpairNotFound"));
    } catch (error) {
        console.error(error);
        showToast(t("toast.unpairError"), "error");
    }

    await refreshLink();
}

function setAutostartStatus(message, tone = "") {
    window.clearTimeout(autostartTimer);
    autostartStatus.textContent = message;
    autostartStatus.classList.toggle("is-error", tone === "error");

    if (message) {
        autostartTimer = window.setTimeout(() => {
            autostartStatus.textContent = "";
            autostartStatus.classList.remove("is-error");
        }, 2600);
    }
}

async function loadAutostart() {
    autostart.disabled = true;

    try {
        autostart.checked = await invoke("autostart_enabled");
    } catch (error) {
        console.error(error);
        setAutostartStatus(t("settings.autostartUnavailable"), "error");
    } finally {
        autostart.disabled = false;
    }
}

async function saveAutostart(enabled) {
    const previous = !enabled;
    autostart.disabled = true;
    setAutostartStatus(t("settings.saving"));

    try {
        autostart.checked = await invoke("set_autostart", { enabled });
        setAutostartStatus(
            autostart.checked ? t("settings.autostartOn") : t("settings.autostartOff"),
        );
    } catch (error) {
        console.error(error);
        autostart.checked = previous;
        setAutostartStatus(t("settings.autostartError"), "error");
    } finally {
        autostart.disabled = false;
    }
}

function bindEvents() {
    bindTabs();

    window.addEventListener("resize", moveTabIndicator);
    document.fonts?.ready.then(moveTabIndicator);

    document.addEventListener("click", (event) => {
        const acceptButton = event.target.closest("[data-pair-accept]");
        if (acceptButton) return void handlePairDecision(acceptButton.dataset.pairAccept, true);

        const rejectButton = event.target.closest("[data-pair-reject]");
        if (rejectButton) return void handlePairDecision(rejectButton.dataset.pairReject, false);

        const unpairButton = event.target.closest("[data-unpair]");
        if (unpairButton) openUnpairConfirm(unpairButton.dataset.unpair);
    });

    $("#confirm-cancel").addEventListener("click", closeUnpairConfirm);
    $("#confirm-accept").addEventListener("click", () => {
        const deviceId = pendingUnpair;
        closeUnpairConfirm();
        if (deviceId) handleUnpair(deviceId);
    });
    $("#confirm-card").addEventListener("click", (event) => {
        if (event.target.id === "confirm-card") closeUnpairConfirm();
    });
    $("#vpn-close")?.addEventListener("click", closeVpnNotice);
    vpnCard?.addEventListener("click", (event) => {
        if (event.target === vpnCard) closeVpnNotice();
    });
    document.addEventListener("keydown", (event) => {
        if (event.key === "Escape" && !$("#confirm-card").hidden) closeUnpairConfirm();
    });

    $("#open-settings").addEventListener("click", () => {
        setAutostartStatus("");
        if (typeof settingsDialog.showModal === "function") {
            settingsDialog.showModal();
        } else {
            settingsDialog.setAttribute("open", "");
        }
        loadAutostart();
    });

    document.querySelector(".dialog-close")?.addEventListener("click", (event) => {
        event.preventDefault();
        settingsDialog.classList.add("is-closing");
        window.setTimeout(() => {
            if (typeof settingsDialog.close === "function") settingsDialog.close();
            else settingsDialog.removeAttribute("open");
            settingsDialog.classList.remove("is-closing");
        }, 120);
    });

    autostart.addEventListener("change", () => saveAutostart(autostart.checked));

    languageSelect?.addEventListener("change", async () => {
        setAutostartStatus("");
        await loadLanguage(languageSelect.value);
    });

    document.addEventListener("visibilitychange", () => {
        if (document.hidden) {
            window.clearInterval(pollTimer);
            pollTimer = null;
        } else if (!pollTimer) {
            pollTimer = window.setInterval(poll, 1500);
            poll();
        }
    });

    window.addEventListener("focus", () => {
        if (!document.hidden) poll();
    });
}

async function init() {
    bindEvents();
    selectTab("pair", { animate: false });
    await loadLanguage(initialLanguage(), { persist: false });
    await refreshLink();
    renderAll();
    moveTabIndicator();
    void tabs.offsetWidth;
    tabs.classList.add("is-ready");
    loadingScreen.classList.add("is-hidden");
    app.classList.add("is-ready");
    app.setAttribute("aria-busy", "false");
    pollTimer = window.setInterval(poll, 1500);
}

window.addEventListener("DOMContentLoaded", init);
