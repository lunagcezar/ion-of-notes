// Minimal administrative portal for ion-of-notes (specs 0665/0666).
// No document editing, private keys, decryption, recovery or MLS mutations.
(() => {
  "use strict";
  const VERSION = "2026-11-08";
  const $ = (id) => document.getElementById(id);
  const state = { token: sessionStorage.getItem("ion-token") || "" };
  const emailSettings = [
    ["email-activity", "email_notifications"],
    ["weekly-digest", "weekly_digest"],
    ["page-update-digest", "page_update_digest"],
  ];
  let tokenMode = "verify";

  function status(text, target) {
    const element = $(target);
    if (element) element.textContent = text || "";
  }

  async function api(path, options = {}) {
    const headers = Object.assign(
      { "ion-of-notes-version": VERSION },
      options.body ? { "content-type": "application/json" } : {},
      state.token ? { authorization: `Bearer ${state.token}` } : {},
      options.headers || {},
    );
    const response = await fetch(path, Object.assign({}, options, { headers }));
    const text = await response.text();
    let body = null;
    try { body = text ? JSON.parse(text) : null; } catch { body = null; }
    if (!response.ok) {
      const message = (body && (body.message || body.error)) || text || `request failed (${response.status})`;
      throw new Error(message);
    }
    return body && Object.hasOwn(body, "data") ? body.data : body;
  }

  function clear(host) {
    while (host.firstChild) host.removeChild(host.firstChild);
  }

  function showAuth() {
    $("auth").classList.remove("hidden");
    $("portal").classList.add("hidden");
  }

  function showPortal() {
    $("auth").classList.add("hidden");
    $("portal").classList.remove("hidden");
    loadAccount();
    loadMembers();
    loadServerStatus();
    loadDevices();
  }

  async function signIn() {
    const email = $("email").value.trim();
    const password = $("password").value;
    if (!email || !password) return status("Email and password are required.", "auth-status");
    const register = $("register-mode").checked;
    try {
      const session = await api(register ? "/api/v2/auth/register" : "/api/v2/auth/login", {
        method: "POST",
        body: JSON.stringify(register
          ? { email, password, invite_token: $("invite-token").value.trim() }
          : { email, password }),
      });
      state.token = session.token;
      sessionStorage.setItem("ion-token", state.token);
      $("password").value = "";
      status("", "auth-status");
      showPortal();
    } catch (error) {
      state.token = "";
      sessionStorage.removeItem("ion-token");
      status(error.message, "auth-status");
    }
  }

  async function signOut() {
    if (state.token) {
      try { await api("/api/v2/auth/logout", { method: "POST" }); } catch { /* best effort */ }
    }
    state.token = "";
    sessionStorage.removeItem("ion-token");
    showAuth();
  }

  async function forgotPassword() {
    const email = $("forgot-email").value.trim();
    if (!email) return status("Enter your account email.", "forgot-status");
    try {
      await api("/api/v2/auth/password/forgot", { method: "POST", body: JSON.stringify({ email }) });
      status("If the account exists, a reset link has been requested.", "forgot-status");
    } catch (error) {
      status(error.message, "forgot-status");
    }
  }

  async function submitToken() {
    const token = $("token-value").value.trim();
    if (!token) return status("Token is required.", "token-status");
    try {
      if (tokenMode === "verify") {
        await api("/api/v2/auth/verify-email", { method: "POST", body: JSON.stringify({ token }) });
        status("Email verified. You can sign in.", "token-status");
      } else {
        const password = $("reset-new").value;
        if (password !== $("reset-confirm").value) return status("The new passwords do not match.", "token-status");
        await api("/api/v2/auth/password/reset", {
          method: "POST",
          body: JSON.stringify({ token, new_password: password }),
        });
        $("reset-new").value = "";
        $("reset-confirm").value = "";
        status("Password reset. Sign in with the new password.", "token-status");
      }
    } catch (error) {
      status(error.message, "token-status");
    }
  }

  function setupTokenPage() {
    const path = location.pathname;
    if (path === "/auth/verify-email") {
      tokenMode = "verify";
      $("token-title").textContent = "Verify email";
      $("token").classList.remove("hidden");
      const token = new URLSearchParams(location.search).get("token") || new URLSearchParams(location.search).get("verify_email");
      if (token) $("token-value").value = token;
    } else if (path === "/auth/reset-password") {
      tokenMode = "reset";
      $("token-title").textContent = "Reset password";
      $("reset-fields").classList.remove("hidden");
      $("token").classList.remove("hidden");
      const token = new URLSearchParams(location.search).get("token") || new URLSearchParams(location.search).get("reset_password");
      if (token) $("token-value").value = token;
    } else if (path === "/invite") {
      const params = new URLSearchParams(location.search);
      const invite = params.get("invite") || params.get("token");
      if (invite) {
        $("register-mode").checked = true;
        $("invite-row").classList.remove("hidden");
        $("invite-token").value = invite;
      }
    }
  }

  async function loadAccount() {
    const token = state.token;
    try {
      const account = await api("/api/v2/auth/account");
      if (state.token !== token) return;
      $("profile-summary").textContent = `${account.name} · ${account.email}${account.email_verified ? " · verified" : " · unverified"}`;
      $("profile-name").value = account.name || "";
      for (const [id, key] of emailSettings) {
        const control = $(id);
        control.checked = Boolean(account[key]);
        control.disabled = !(account.email_delivery_available || control.checked);
      }
      $("send-test-email").disabled = !account.email_delivery_available || account.email_test === "queued";
      const messages = {
        queued: "Waiting for the email provider.",
        accepted: "The provider accepted the message. Check your inbox.",
        rejected: "The provider rejected the message.",
        unconfirmed: "The provider did not confirm the request.",
      };
      status(messages[account.email_test] || "", "email-test-status");
      const sessions = $("sessions");
      clear(sessions);
      for (const session of account.sessions || []) {
        const row = document.createElement("div");
        row.className = "session-row";
        const label = document.createElement("span");
        label.textContent = `${session.id} · ${session.signed_in_at}${session.current ? " · current" : ""}`;
        row.appendChild(label);
        if (!session.current) {
          const revoke = document.createElement("button");
          revoke.type = "button";
          revoke.className = "secondary";
          revoke.textContent = "Sign out";
          revoke.addEventListener("click", () => revokeSession(session.id));
          row.appendChild(revoke);
        }
        sessions.appendChild(row);
      }
    } catch (error) {
      if (state.token === token) status(error.message, "account-status");
    }
  }

  async function saveName() {
    try {
      await api("/api/v2/auth/account", {
        method: "PATCH",
        body: JSON.stringify({ name: $("profile-name").value.trim() }),
      });
      status("Name saved.", "account-status");
      await loadAccount();
    } catch (error) {
      status(error.message, "account-status");
    }
  }

  async function saveEmailSetting(id, key) {
    const control = $(id);
    const enabled = control.checked;
    control.disabled = true;
    try {
      await api("/api/v2/auth/account", {
        method: "PATCH",
        body: JSON.stringify({ [key]: enabled }),
      });
      await loadAccount();
    } catch (error) {
      control.checked = !enabled;
      control.disabled = false;
      status(error.message, "digest-status");
    }
  }

  async function sendTestEmail() {
    $("send-test-email").disabled = true;
    status("Requesting test email…", "email-test-status");
    try {
      await api("/api/v2/auth/account/email-test", { method: "POST" });
      await loadAccount();
    } catch (error) {
      $("send-test-email").disabled = false;
      status(error.message, "email-test-status");
    }
  }

  async function changePassword() {
    const current = $("current-password").value;
    const next = $("new-password").value;
    if (next !== $("confirm-password").value) return status("The new passwords do not match.", "account-status");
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

  async function revokeSession(sessionId) {
    try {
      await api("/api/v2/auth/account/sessions", {
        method: "POST",
        body: JSON.stringify({ session_id: sessionId }),
      });
      status("Session signed out.", "account-status");
      await loadAccount();
    } catch (error) {
      status(error.message, "account-status");
    }
  }

  async function revokeOthers() {
    try {
      await api("/api/v2/auth/account/sessions", {
        method: "POST",
        body: JSON.stringify({ session_id: null }),
      });
      status("Other sessions signed out.", "account-status");
      await loadAccount();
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

  async function loadMembers() {
    const host = $("members");
    clear(host);
    try {
      const list = await api("/api/v2/members?page_size=100");
      for (const member of list.results || []) {
        const row = document.createElement("div");
        row.className = "member-row";
        const name = document.createElement("span");
        name.className = "name";
        name.textContent = `${member.name} · ${member.email}`;
        const role = document.createElement("select");
        for (const value of ["Owner", "Admin", "Member", "Guest"]) {
          const option = document.createElement("option");
          option.value = value;
          option.textContent = value;
          option.selected = member.role === value;
          role.appendChild(option);
        }
        role.addEventListener("change", () => updateRole(member.id, role.value));
        const remove = document.createElement("button");
        remove.type = "button";
        remove.className = "secondary";
        remove.textContent = "Remove guest";
        remove.addEventListener("click", () => removeGuest(member.id));
        row.append(name, role, remove);
        host.appendChild(row);
      }
    } catch (error) {
      status(error.message, "invite-result");
    }
  }

  async function updateRole(memberId, role) {
    try {
      await api(`/api/v2/members/${encodeURIComponent(memberId)}`, {
        method: "PATCH",
        body: JSON.stringify({ role }),
      });
      status("Member role updated.", "invite-result");
    } catch (error) {
      status(error.message, "invite-result");
    }
    await loadMembers();
  }

  async function removeGuest(memberId) {
    try {
      await api(`/api/v2/members/${encodeURIComponent(memberId)}`, { method: "DELETE" });
      status("Guest removed.", "invite-result");
    } catch (error) {
      status(error.message, "invite-result");
    }
    await loadMembers();
  }

  async function sendInvite() {
    try {
      const invitation = await api("/api/v2/members/invitations", {
        method: "POST",
        body: JSON.stringify({
          email: $("invite-email").value.trim(),
          role: $("invite-role").value,
          message: $("invite-message").value.trim(),
        }),
      });
      $("invite-email").value = "";
      $("invite-message").value = "";
      const token = invitation && invitation.token ? ` Invite link: /invite?invite=${encodeURIComponent(invitation.token)}` : "";
      status(`Invitation queued.${token}`, "invite-result");
      await loadMembers();
    } catch (error) {
      status(error.message, "invite-result");
    }
  }

  async function loadServerStatus() {
    try {
      const health = await api("/health");
      let ready = "unavailable";
      try { ready = await api("/ready"); } catch { ready = "not ready"; }
      $("server-status").textContent = `Server: ${health} · Readiness: ${ready}`;
    } catch (error) {
      $("server-status").textContent = `Server status unavailable: ${error.message}`;
    }
  }

  async function loadDevices() {
    const host = $("devices");
    clear(host);
    try {
      const devices = await api("/api/v2/e2ee/devices");
      if (!Array.isArray(devices) || !devices.length) {
        status("No enrolled encrypted devices.", "device-status");
        return;
      }
      for (const device of devices) {
        const row = document.createElement("div");
        row.className = "member-row";
        const label = document.createElement("span");
        const trust = device.revoked_at ? "revoked" : device.trusted_at ? "trusted" : "pending";
        label.textContent = `${device.label} · ${device.device_id} · ${trust}`;
        row.appendChild(label);
        host.appendChild(row);
      }
      status("Read-only device metadata; device verification and recovery stay in native clients.", "device-status");
    } catch {
      status("Device directory is unavailable or requires an E2EE workspace.", "device-status");
    }
  }

  $("login").addEventListener("click", signIn);
  $("logout").addEventListener("click", signOut);
  $("forgot-password").addEventListener("click", forgotPassword);
  $("token-submit").addEventListener("click", submitToken);
  $("register-mode").addEventListener("change", () => {
    $("invite-row").classList.toggle("hidden", !$("register-mode").checked);
  });
  $("save-name").addEventListener("click", saveName);
  $("change-password").addEventListener("click", changePassword);
  $("revoke-others").addEventListener("click", revokeOthers);
  $("reset-member").addEventListener("click", resetMember);
  $("send-test-email").addEventListener("click", sendTestEmail);
  $("send-invite").addEventListener("click", sendInvite);
  for (const [id, key] of emailSettings) $(id).addEventListener("change", () => saveEmailSetting(id, key));

  setupTokenPage();
  if (state.token) showPortal();
  else showAuth();
})();
