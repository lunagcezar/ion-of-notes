// Minimal browser client for the ion-of-notes v2 API (spec-153).
// No framework, no external origin, no inline script.
(() => {
  "use strict";

  const VERSION = "2026-11-08";
  const $ = (id) => document.getElementById(id);
  const state = {
    token: sessionStorage.getItem("ion-token") || "",
    page: null,
    workspaceId: null,
    socket: null,
    socketSeq: 0,
    reconnectTimer: null,
    pingTimer: null,
    reconnectDelay: 1000,
    dirtyBlocks: new Set(),
    pendingRemoteReload: false,
  };
  let searchTimer = null;
  let searchController = null;
  let searchSeq = 0;
  const narrowViewport = matchMedia("(max-width: 720px)");
  const preferences = { direction: "auto", compact: false, closePageList: true };
  let pushBrowser = null;
  let emailPoll = null;
  const emailSettings = [
    ["email-activity", "email_notifications"],
    ["weekly-digest", "weekly_digest"],
    ["page-update-digest", "page_update_digest"],
  ];

  async function loadEmailSettings() {
    clearTimeout(emailPoll);
    const token = state.token;
    try {
      const account = await api("/api/v2/auth/account");
      if (state.token !== token) return;
      for (const [id, key] of emailSettings) {
        const control = $(id);
        control.checked = Boolean(account[key]);
        control.disabled = !(account.email_delivery_available || control.checked);
      }
      status(account.email_delivery_available ? "Mondays at 08:00 UTC." : "Email delivery is unavailable.", "digest-status");
      $("send-test-email").disabled = !account.email_delivery_available || account.email_test === "queued";
      const messages = {
        queued: "Waiting for the email provider.",
        accepted: "The provider accepted the message. Check your inbox.",
        rejected: "The provider rejected the message. Check the sender and server credentials.",
        unconfirmed: "The provider did not confirm the request.",
      };
      status(messages[account.email_test] || "", "email-test-status");
      if (account.email_test === "queued") emailPoll = setTimeout(loadEmailSettings, 2000);
    } catch (error) {
      if (state.token === token) status(error.message, "digest-status");
    }
  }

  async function saveEmailSetting(id, key) {
    const token = state.token;
    const control = $(id);
    const enabled = control.checked;
    control.disabled = true;
    try {
      await api("/api/v2/auth/account", {
        method: "PATCH",
        body: JSON.stringify({ [key]: enabled }),
      });
      if (state.token === token) await loadEmailSettings();
    } catch (error) {
      if (state.token === token) {
        control.checked = !enabled;
        control.disabled = false;
        status(error.message, "digest-status");
      }
    }
  }

  async function sendTestEmail() {
    const token = state.token;
    const button = $("send-test-email");
    button.disabled = true;
    status("Requesting a test email…", "email-test-status");
    try {
      await api("/api/v2/auth/account/email-test", { method: "POST" });
      if (state.token === token) await loadEmailSettings();
    } catch (error) {
      if (state.token === token) {
        button.disabled = false;
        status(error.message, "email-test-status");
      }
    }
  }

  async function setupPush() {
    const token = state.token;
    pushBrowser = null;
    $("enable-push").disabled = true;
    $("disable-push").disabled = true;
    if (!isSecureContext || baseUrl() !== location.origin || !("serviceWorker" in navigator) || !("PushManager" in window)) {
      return status("Browser push requires this workspace on a supported secure browser.", "push-status");
    }
    try {
      const settings = await api("/api/v2/auth/push");
      if (!settings.public_key) return status("Browser push is not configured on this server.", "push-status");
      const registration = await navigator.serviceWorker.register("/push-worker.js");
      await navigator.serviceWorker.ready;
      const subscription = await registration.pushManager.getSubscription();
      if (state.token !== token) return;
      const key = Uint8Array.from(atob(settings.public_key.replace(/-/g, "+").replace(/_/g, "/")), c => c.charCodeAt(0));
      pushBrowser = { registration, key, subscription };
      $("enable-push").disabled = false;
      $("disable-push").disabled = !subscription;
      status("", "push-status");
    } catch (error) {
      status(error.message, "push-status");
    }
  }

  async function enablePush() {
    const browser = pushBrowser;
    if (!browser) return;
    $("enable-push").disabled = true;
    try {
      if (browser.subscription && browser.subscription.options.applicationServerKey
          && String(new Uint8Array(browser.subscription.options.applicationServerKey)) !== String(browser.key)) {
        throw new Error("The server push key changed. Disable browser push and enable it again.");
      }
      browser.subscription ||= await browser.registration.pushManager.subscribe({
        userVisibleOnly: true,
        applicationServerKey: browser.key,
      });
      if (pushBrowser !== browser) return;
      await api("/api/v2/auth/push", {
        method: "POST",
        body: JSON.stringify(browser.subscription),
      });
      status("Browser push enabled for this session.", "push-status");
    } catch (error) {
      status(error.message, "push-status");
    } finally {
      if (pushBrowser === browser) {
        $("enable-push").disabled = false;
        $("disable-push").disabled = !browser.subscription;
      }
    }
  }

  async function disablePush() {
    const browser = pushBrowser;
    if (!browser) return;
    $("disable-push").disabled = true;
    try {
      await api("/api/v2/auth/push", { method: "DELETE" });
      if (browser.subscription) await browser.subscription.unsubscribe();
      browser.subscription = null;
      status("Browser push disabled.", "push-status");
    } catch (error) {
      status(error.message, "push-status");
    } finally {
      if (pushBrowser === browser) $("disable-push").disabled = !browser.subscription;
    }
  }

  function setPageList(open) {
    $("workspace").classList.toggle("pages-open", open);
    $("toggle-pages").setAttribute("aria-expanded", String(open));
  }

  function applyPreferences() {
    $("workspace").classList.toggle("compact-editor", preferences.compact);
    for (const field of document.querySelectorAll("#blocks textarea")) {
      field.dir = preferences.direction;
    }
  }

  function setupPreferences() {
    try {
      const saved = JSON.parse(localStorage.getItem("ion-browser-preferences") || "{}") || {};
      if (["auto", "ltr", "rtl"].includes(saved.direction)) preferences.direction = saved.direction;
      if (typeof saved.compact === "boolean") preferences.compact = saved.compact;
      if (typeof saved.closePageList === "boolean") preferences.closePageList = saved.closePageList;
    } catch { /* storage can be unavailable */ }
    $("text-direction").value = preferences.direction;
    $("compact-editor").checked = preferences.compact;
    $("close-page-list").checked = preferences.closePageList;
    applyPreferences();
    $("mobile-preferences").addEventListener("change", () => {
      preferences.direction = $("text-direction").value;
      preferences.compact = $("compact-editor").checked;
      preferences.closePageList = $("close-page-list").checked;
      applyPreferences();
      try {
        localStorage.setItem("ion-browser-preferences", JSON.stringify(preferences));
      } catch { /* preferences remain active for this tab */ }
    });
    $("toggle-pages").addEventListener("click", () => {
      setPageList(!$("workspace").classList.contains("pages-open"));
    });
  }

  function baseUrl() {
    const entered = $("server").value.trim().replace(/\/+$/, "");
    return entered || location.origin;
  }

  function status(text, target = "page-status") {
    $(target).textContent = text || "";
  }

  async function api(path, options = {}) {
    const { headers: extraHeaders, ...fetchOptions } = options;
    const rawBody =
      typeof Blob !== "undefined" && options.body instanceof Blob ||
      typeof ArrayBuffer !== "undefined" && options.body instanceof ArrayBuffer;
    const headers = Object.assign(
      { "ion-of-notes-version": VERSION },
      options.body && !rawBody ? { "content-type": "application/json" } : {},
      state.token ? { authorization: `Bearer ${state.token}` } : {},
      extraHeaders || {},
    );
    const response = await fetch(`${baseUrl()}${path}`, { ...fetchOptions, headers });
    const text = await response.text();
    let body = null;
    try { body = text ? JSON.parse(text) : null; } catch { body = null; }
    if (!response.ok) {
      const message = (body && (body.message || body.error || (body.data && body.data.message))) || text ||
        `request failed (${response.status})`;
      throw new Error(message);
    }
    return body && Object.hasOwn(body, "data") ? body.data : body;
  }

  function showAuth() {
    $("auth").classList.remove("hidden");
    $("workspace").classList.add("hidden");
    $("logout").classList.add("hidden");
  }

  function showWorkspace() {
    $("auth").classList.add("hidden");
    $("workspace").classList.remove("hidden");
    $("logout").classList.remove("hidden");
    setupPush();
    loadEmailSettings();
    connectRealtime();
  }

  function realtimeUrl(ticket) {
    const base = baseUrl();
    const socketBase = base.startsWith("https:")
      ? `wss://${base.slice(6)}`
      : base.startsWith("http:")
        ? `ws://${base.slice(5)}`
        : base;
    return `${socketBase}/ws/workspace/${encodeURIComponent(state.workspaceId)}?ticket=${encodeURIComponent(ticket)}&since=${state.socketSeq}`;
  }

  async function ensureWorkspaceId() {
    if (state.workspaceId) return;
    const workspace = await api("/api/v2/workspace");
    state.workspaceId = workspace && workspace.settings ? workspace.settings.id : null;
    if (!state.workspaceId) throw new Error("workspace id is unavailable");
  }

  function stopPing() {
    if (state.pingTimer) clearInterval(state.pingTimer);
    state.pingTimer = null;
  }

  function startPing(socket) {
    stopPing();
    state.pingTimer = setInterval(() => {
      if (state.socket === socket && socket.readyState === WebSocket.OPEN) {
        socket.send(JSON.stringify({ type: "ping" }));
      }
    }, 25000);
  }

  function disconnectRealtime() {
    if (state.reconnectTimer) clearTimeout(state.reconnectTimer);
    state.reconnectTimer = null;
    stopPing();
    const socket = state.socket;
    state.socket = null;
    if (socket) socket.close();
    state.dirtyBlocks.clear();
    state.pendingRemoteReload = false;
    $("presence").textContent = "";
    status("", "realtime-status");
  }

  function scheduleReconnect() {
    if (!state.token || state.reconnectTimer) return;
    const delay = state.reconnectDelay;
    state.reconnectDelay = Math.min(15000, Math.max(1000, delay * 2));
    state.reconnectTimer = setTimeout(() => {
      state.reconnectTimer = null;
      connectRealtime();
    }, delay);
  }

  async function connectRealtime() {
    if (!state.token || state.socket) return;
    const token = state.token;
    try {
      await ensureWorkspaceId();
      const ticket = await api("/api/v2/realtime/ticket", { method: "POST" });
      if (state.token !== token) return;
      const socket = new WebSocket(realtimeUrl(ticket.ticket));
      state.socket = socket;
      socket.addEventListener("open", () => {
        if (state.socket !== socket) return;
        state.reconnectDelay = 1000;
        status("Live.", "realtime-status");
        startPing(socket);
      });
      socket.addEventListener("message", (event) => {
        if (state.socket !== socket) return;
        let message;
        try { message = JSON.parse(event.data); } catch { return; }
        handleRealtimeMessage(message);
      });
      socket.addEventListener("close", () => {
        if (state.socket !== socket) return;
        state.socket = null;
        stopPing();
        status("Reconnecting…", "realtime-status");
        scheduleReconnect();
      });
      socket.addEventListener("error", () => {
        if (state.socket === socket) status("Realtime connection error; retrying…", "realtime-status");
      });
    } catch (error) {
      state.socket = null;
      status("Realtime unavailable; reconnecting…", "realtime-status");
      scheduleReconnect();
    }
  }

  function handleRealtimeMessage(message) {
    if (!message || typeof message !== "object") return;
    if (message.type === "ready") {
      state.socketSeq = message.seq || 0;
      status("Live.", "realtime-status");
      if (message.reset_required) refreshFromServer();
      return;
    }
    if (message.type === "change") {
      const change = message.change || {};
      if (change.seq) state.socketSeq = Math.max(state.socketSeq, change.seq);
      const pageId = change.page_id || change.pageId;
      if (state.page && pageId === state.page.id) {
        if (state.dirtyBlocks.size) {
          state.pendingRemoteReload = true;
        } else {
          refreshCurrentPage();
        }
      } else {
        loadPages();
      }
      return;
    }
    if (message.type === "presence") {
      const names = (message.members || [])
        .map((member) => member.name || member.member_id)
        .filter(Boolean);
      $("presence").textContent = names.length ? `Active: ${names.join(", ")}` : "";
      return;
    }
    if (message.type === "resync") {
      status(message.reason || "Reloading workspace.", "realtime-status");
      refreshFromServer();
      return;
    }
    if (message.type === "error") {
      status(message.message || message.code || "Realtime error.", "realtime-status");
    }
  }

  async function refreshCurrentPage() {
    if (!state.page || state.dirtyBlocks.size) return;
    await openPage(state.page.id);
  }

  async function refreshFromServer() {
    await loadPages();
    if (state.page) await openPage(state.page.id);
  }

  function findBlock(blocks, id) {
    for (const block of blocks || []) {
      if (block.id === id) return block;
      const found = findBlock(block.children, id);
      if (found) return found;
    }
    return null;
  }

  async function signIn() {
    const email = $("email").value.trim();
    const password = $("password").value;
    if (!email || !password) return status("Email and password are required.", "auth-status");
    const register = $("register-mode").checked;
    try {
      const session = await api(register ? "/api/v2/auth/register" : "/api/v2/auth/login", {
        method: "POST",
        body: JSON.stringify(
          register
            ? { email, password, invite_token: $("invite-token").value.trim() }
            : { email, password },
        ),
      });
      state.token = session.token;
      sessionStorage.setItem("ion-token", state.token);
      $("password").value = "";
      status(register ? "Account created." : "Signed in.", "auth-status");
      showWorkspace();
      await loadPages();
    } catch (error) {
      sessionStorage.removeItem("ion-token");
      state.token = "";
      status(error.message, "auth-status");
    }
  }

  async function signOut() {
    if (state.token) {
      try { await api("/api/v2/auth/logout", { method: "POST" }); } catch { /* best effort */ }
    }
    disconnectRealtime();
    sessionStorage.removeItem("ion-token");
    state.token = "";
    state.workspaceId = null;
    state.socketSeq = 0;
    clearTimeout(emailPoll);
    pushBrowser = null;
    state.page = null;
    showAuth();
  }

  async function loadPages() {
    try {
      const pages = [];
      let cursor = null;
      do {
        const suffix = cursor ? `&start_cursor=${encodeURIComponent(cursor)}` : "";
        const list = await api(`/api/v2/pages?page_size=100${suffix}`);
        pages.push(...(list.results || []));
        cursor = list.next_cursor;
      } while (cursor && pages.length < 2000);
      const nav = $("pages");
      nav.textContent = "";
      for (const page of pages) {
        const link = document.createElement("a");
        link.className = "page-link";
        link.href = "#";
        link.textContent = page.title || "Untitled";
        link.addEventListener("click", (event) => {
          event.preventDefault();
          openPage(page.id);
        });
        nav.appendChild(link);
      }
      if (!state.page && pages.length) await openPage(pages[0].id);
    } catch (error) {
      status(error.message);
    }
  }

  async function openPage(id) {
    try {
      const page = await api(`/api/v2/pages/${encodeURIComponent(id)}`);
      state.page = page;
      $("page-title").textContent = page.title || "Untitled";
      for (const link of document.querySelectorAll(".page-link")) {
        link.classList.toggle("active", link.textContent === (page.title || "Untitled"));
      }
      renderBlocks(page);
      await loadPageImage(page);
      await loadPageVideos(page);
      if (narrowViewport.matches && preferences.closePageList) setPageList(false);
    } catch (error) {
      status(error.message);
    }
  }

  function renderBlocks(page) {
    const host = $("blocks");
    host.textContent = "";
    const blocks = page.blocks || [];
    if (!blocks.length) {
      host.textContent = "This page has no blocks yet.";
      return;
    }
    renderBlockTree(host, blocks, 0);
  }

  async function loadPageImage(page) {
    const preview = $("page-image-preview");
    if (!page || !page.icon || !page.icon.startsWith("asset:")) {
      preview.hidden = true;
      preview.removeAttribute("src");
      return;
    }
    try {
      const asset = await api(`/api/v2/media/${encodeURIComponent(page.icon.slice(6))}`);
      if (!state.page || state.page.id !== page.id) return;
      preview.src = `data:${asset.mime};base64,${asset.data}`;
      preview.hidden = false;
    } catch (error) {
      preview.hidden = true;
      status(error.message, "media-status");
    }
  }

  async function uploadPageImage() {
    const input = $("page-image-file");
    const file = input.files && input.files[0];
    if (!state.page) return status("Select a page first.", "media-status");
    if (!file) return status("Choose an image to upload.", "media-status");
    if (file.size > 5 * 1024 * 1024) return status("The image is too large (max 5 MB).", "media-status");
    const button = $("upload-page-image");
    button.disabled = true;
    status("Uploading image...", "media-status");
    try {
      const page = await api(`/api/v2/pages/${encodeURIComponent(state.page.id)}`);
      const asset = await api(
        `/api/v2/media?page_id=${encodeURIComponent(page.id)}&kind=page_icon`,
        { method: "POST", body: file },
      );
      page.icon = `asset:${asset.id}`;
      const updated = await api(`/api/v2/pages/${encodeURIComponent(page.id)}`, {
        method: "PATCH",
        body: JSON.stringify(page),
      });
      state.page = updated;
      await loadPageImage(updated);
      status(`Page image uploaded as ${asset.name}.`, "media-status");
    } catch (error) {
      status(error.message, "media-status");
    } finally {
      button.disabled = false;
      input.value = "";
    }
  }

  async function videoTicket(id) {
    const ticket = await api(`/api/v2/media/blob/${encodeURIComponent(id)}/ticket`, {
      method: "POST",
    });
    return `${baseUrl()}${ticket.stream_url}?ticket=${encodeURIComponent(ticket.ticket)}`;
  }

  async function loadPageVideos(page) {
    const host = $("page-videos");
    host.textContent = "";
    if (!page) return;
    try {
      const videos = await api(`/api/v2/media/video?page_id=${encodeURIComponent(page.id)}`);
      if (!state.page || state.page.id !== page.id) return;
      for (const video of videos) {
        const figure = document.createElement("figure");
        figure.className = "video-item";
        const element = document.createElement("video");
        element.controls = true;
        element.preload = "none";
        element.playsInline = true;
        const player = document.createElement("button");
        player.type = "button";
        player.className = "secondary";
        player.textContent = `Play ${video.name}`;
        const caption = document.createElement("figcaption");
        caption.textContent = video.name;
        const load = async () => {
          element.src = await videoTicket(video.id);
          element.load();
        };
        player.addEventListener("click", async () => {
          player.disabled = true;
          try {
            await load();
            await element.play();
          } catch (error) {
            status(error.message, "video-status");
          } finally {
            player.disabled = false;
          }
        });
        element.addEventListener("error", async () => {
          if (!element.src) return;
          try { await load(); } catch (error) { status(error.message, "video-status"); }
        });
        figure.append(player, element, caption);
        host.appendChild(figure);
      }
    } catch (error) {
      status(error.message, "video-status");
    }
  }

  async function uploadPageVideo() {
    const input = $("video-file");
    const file = input.files && input.files[0];
    if (!state.page) return status("Select a page first.", "video-status");
    if (!file) return status("Choose a video to upload.", "video-status");
    if (file.size > 50 * 1024 * 1024) {
      return status("The video is too large (max 50 MB).", "video-status");
    }
    const button = $("upload-page-video");
    button.disabled = true;
    status("Uploading video...", "video-status");
    try {
      const video = await api(
        `/api/v2/media/video?page_id=${encodeURIComponent(state.page.id)}`,
        { method: "POST", body: file },
      );
      status(`Video uploaded as ${video.name}.`, "video-status");
      await loadPageVideos(state.page);
    } catch (error) {
      status(error.message, "video-status");
    } finally {
      button.disabled = false;
      input.value = "";
    }
  }

  function renderBlockTree(host, blocks, depth) {
    for (const block of blocks) {
      renderInto(host, block, depth);
      if (block.children && block.children.length) {
        renderBlockTree(host, block.children, depth + 1);
      }
    }
  }

  function renderInto(host, block, depth) {
    const row = document.createElement("div");
    row.className = "block";
    if (depth > 0) row.style.marginLeft = `${depth * 18}px`;
    const kind = document.createElement("div");
    kind.className = "kind";
    kind.textContent = (block.kind || "").replace(/([a-z])([A-Z])/g, "$1 $2").toLowerCase();
    const area = document.createElement("textarea");
    area.dir = preferences.direction;
    area.value = block.text || "";
    area.rows = Math.max(1, Math.ceil((block.text || "").length / 70));
    const pageId = state.page ? state.page.id : "";
    area.addEventListener("input", () => state.dirtyBlocks.add(block.id));
    area.addEventListener("blur", () => saveBlock(pageId, block, area.value));
    row.append(kind, area);
    host.appendChild(row);
  }

  async function saveBlock(pageId, block, text) {
    if (text === (block.text || "")) {
      state.dirtyBlocks.delete(block.id);
      return;
    }
    try {
      const latest = pageId
        ? await api(`/api/v2/pages/${encodeURIComponent(pageId)}`)
        : null;
      const latestBlock = latest ? findBlock(latest.blocks, block.id) : null;
      if (latestBlock && latestBlock.text !== (block.text || "") && latestBlock.text !== text) {
        status("Remote edit conflict: your local text was kept here. Copy it before reloading.", "page-status");
        return;
      }
      await api(`/api/v2/blocks/${encodeURIComponent(block.id)}`, {
        method: "PATCH",
        body: JSON.stringify({ text }),
      });
      block.text = text;
      state.dirtyBlocks.delete(block.id);
      status("Saved.");
      if (!state.dirtyBlocks.size && state.pendingRemoteReload) {
        state.pendingRemoteReload = false;
        await refreshCurrentPage();
      }
    } catch (error) {
      status(error.message);
    }
  }

  async function createPage() {
    const title = $("new-title").value.trim();
    if (!title) return;
    try {
      const page = await api("/api/v2/pages", {
        method: "POST",
        body: JSON.stringify({ title, icon: "", parent: null }),
      });
      $("new-title").value = "";
      await loadPages();
      await openPage(page.id);
    } catch (error) {
      status(error.message);
    }
  }

  function search() {
    const query = $("search").value.trim();
    clearTimeout(searchTimer);
    if (!query) {
      $("search-results").textContent = "";
      return;
    }
    searchTimer = setTimeout(() => runSearch(query, ++searchSeq), 300);
  }

  async function runSearch(query, sequence) {
    if (searchController) searchController.abort();
    const controller = new AbortController();
    searchController = controller;
    const host = $("search-results");
    try {
      const list = await api(
        `/api/v2/search?q=${encodeURIComponent(query)}&page_size=20`,
        { signal: controller.signal },
      );
      if (sequence !== searchSeq) return;
      host.textContent = "";
      for (const result of list.results || []) {
        const link = document.createElement("a");
        link.className = "page-link";
        link.href = "#";
        link.textContent = result.page_title || "Untitled";
        link.addEventListener("click", (event) => {
          event.preventDefault();
          openPage(result.page_id);
        });
        host.appendChild(link);
      }
      if (!(list.results || []).length) host.textContent = "No matches.";
    } catch (error) {
      if (error.name === "AbortError") return;
      status(error.message);
    }
  }

  async function changePassword() {
    const current = $("current-password").value;
    const next = $("new-password").value;
    if (next !== $("confirm-password").value) {
      return status("The new passwords do not match.", "account-status");
    }
    try {
      const session = await api("/api/v2/auth/password", {
        method: "POST",
        body: JSON.stringify({ current_password: current, new_password: next }),
      });
      state.token = session.token;
      sessionStorage.setItem("ion-token", state.token);
      $("current-password").value = "";
      $("new-password").value = "";
      $("confirm-password").value = "";
      status("Password changed; other sessions were signed out.", "account-status");
    } catch (error) {
      status(error.message, "account-status");
    }
  }

  async function resetMember() {
    try {
      await api("/api/v2/auth/reset", {
        method: "POST",
        body: JSON.stringify({
          email: $("reset-email").value.trim(),
          new_password: $("reset-password").value,
        }),
      });
      $("reset-password").value = "";
      status("Member password reset.", "account-status");
    } catch (error) {
      status(error.message, "account-status");
    }
  }

  $("server").value = location.origin;
  setupPreferences();
  $("register-mode").addEventListener("change", () => {
    $("invite-row").classList.toggle("hidden", !$("register-mode").checked);
  });
  $("login").addEventListener("click", signIn);
  $("logout").addEventListener("click", signOut);
  $("enable-push").addEventListener("click", enablePush);
  $("disable-push").addEventListener("click", disablePush);
  for (const [id, key] of emailSettings) $(id).addEventListener("change", () => saveEmailSetting(id, key));
  $("send-test-email").addEventListener("click", sendTestEmail);
  $("create").addEventListener("click", createPage);
  $("search").addEventListener("input", search);
  $("change-password").addEventListener("click", changePassword);
  $("reset-member").addEventListener("click", resetMember);
  $("upload-page-image").addEventListener("click", uploadPageImage);
  $("upload-page-video").addEventListener("click", uploadPageVideo);

  if (state.token) {
    showWorkspace();
    loadPages().catch(() => showAuth());
  } else {
    showAuth();
  }
})();
