// Ion of Notes JavaScript/TypeScript SDK (spec 589).
// No framework dependency; uses the standard Fetch API (Node 18+, browsers).

export const API_VERSION = "2026-11-08";

export class IonApiError extends Error {
  constructor(status, code, message, requestId, body) {
    super(message || `request failed (${status})`);
    this.name = "IonApiError";
    this.status = status;
    this.code = code;
    this.requestId = requestId;
    this.body = body;
  }
}

export class Client {
  constructor({ baseUrl, token, version = API_VERSION, fetchImpl } = {}) {
    if (!baseUrl) throw new Error("baseUrl is required");
    this.baseUrl = String(baseUrl).replace(/\/+$/, "");
    this.token = token || "";
    this.version = version;
    this.fetch = fetchImpl || globalThis.fetch;
    if (typeof this.fetch !== "function") {
      throw new Error("Fetch API is unavailable; pass fetchImpl");
    }
  }

  async request(method, path, { body, query, headers } = {}) {
    const url = new URL(this.baseUrl + path);
    if (query) {
      for (const [key, value] of Object.entries(query)) {
        if (value !== undefined && value !== null && value !== "") {
          url.searchParams.set(key, String(value));
        }
      }
    }
    const finalHeaders = {
      "Ion-Of-Notes-Version": this.version,
      ...(this.token ? { Authorization: `Bearer ${this.token}` } : {}),
      ...(body !== undefined ? { "Content-Type": "application/json" } : {}),
      ...(headers || {}),
    };
    const response = await this.fetch(url, {
      method,
      headers: finalHeaders,
      body: body !== undefined ? JSON.stringify(body) : undefined,
    });
    const text = await response.text();
    let payload = null;
    try {
      payload = text ? JSON.parse(text) : null;
    } catch {
      payload = null;
    }
    if (!response.ok) {
      const message =
        (payload && (payload.message || payload.error)) ||
        `request failed (${response.status})`;
      throw new IonApiError(
        response.status,
        payload && payload.code,
        message,
        payload && payload.request_id,
        payload,
      );
    }
    if (payload && typeof payload === "object" && Object.hasOwn(payload, "data")) {
      if (payload.error) throw new IonApiError(response.status, null, payload.error, null, payload);
      return payload.data;
    }
    return payload;
  }

  openapi() {
    return this.request("GET", "/api/v2/openapi.json");
  }

  workspace() {
    return this.request("GET", "/api/v2/workspace");
  }

  listPages({ pageSize = 100, startCursor } = {}) {
    return this.request("GET", "/api/v2/pages", {
      query: { page_size: pageSize, start_cursor: startCursor },
    });
  }

  async allPages() {
    const pages = [];
    let cursor;
    do {
      const response = await this.listPages({ startCursor: cursor });
      pages.push(...(response.results || []));
      cursor = response.next_cursor;
    } while (cursor);
    return pages;
  }

  getPage(id) {
    return this.request("GET", `/api/v2/pages/${encodeURIComponent(id)}`);
  }

  createPage({ title, icon = "", parent = null }) {
    return this.request("POST", "/api/v2/pages", {
      body: { title, icon, parent },
    });
  }

  updatePage(id, page) {
    return this.request("PATCH", `/api/v2/pages/${encodeURIComponent(id)}`, {
      body: page,
    });
  }

  search(query, { pageSize = 20, startCursor } = {}) {
    return this.request("GET", "/api/v2/search", {
      query: { q: query, page_size: pageSize, start_cursor: startCursor },
    });
  }

  queryView(id, { filter, sorts, pageSize = 100, startCursor } = {}) {
    return this.request("POST", `/api/v2/views/${encodeURIComponent(id)}/query`, {
      query: { page_size: pageSize, start_cursor: startCursor },
      body: { ...(filter ? { filter } : {}), ...(sorts ? { sorts } : {}) },
    });
  }

  listDatabases() {
    return this.request("GET", "/api/v2/databases");
  }

  createDatabase({ title, parentPageId, isInline = true }) {
    return this.request("POST", "/api/v2/databases", {
      body: {
        title,
        parent_page_id: parentPageId || null,
        is_inline: isInline,
      },
    });
  }

  createDataSource(databaseId, { title, properties = {} }) {
    return this.request(
      "POST",
      `/api/v2/databases/${encodeURIComponent(databaseId)}/data_sources`,
      { body: { title, properties } },
    );
  }

  queryDataSource(id, { pageSize = 100, startCursor } = {}) {
    return this.request("POST", `/api/v2/data_sources/${encodeURIComponent(id)}/query`, {
      query: { page_size: pageSize, start_cursor: startCursor },
    });
  }

  createToken({ name, scopes, expiresInDays }) {
    return this.request("POST", "/api/v2/auth/tokens", {
      body: {
        name,
        scopes,
        ...(expiresInDays !== undefined ? { expires_in_days: expiresInDays } : {}),
      },
    });
  }

  listTokens() {
    return this.request("GET", "/api/v2/auth/tokens");
  }

  deleteToken(id) {
    return this.request("DELETE", `/api/v2/auth/tokens/${encodeURIComponent(id)}`);
  }

  getEncryptedVault() {
    return this.request("GET", "/api/v2/e2ee/vault");
  }

  putEncryptedVault(envelope) {
    return this.request("PUT", "/api/v2/e2ee/vault", { body: { envelope } });
  }

  deleteEncryptedVault() {
    return this.request("DELETE", "/api/v2/e2ee/vault");
  }
}

export default Client;
