"""Ion of Notes v2 API client (spec 589).

Standard-library only (Python 3.9+); no third-party packages are required.
"""

from __future__ import annotations

import json
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Dict, Iterable, List, Mapping, Optional

API_VERSION = "2026-11-08"


class IonApiError(Exception):
    """Structured API or transport error."""

    def __init__(self, status: int, code: Optional[str], message: str, request_id: Optional[str] = None, body: Any = None):
        super().__init__(message)
        self.status = status
        self.code = code
        self.request_id = request_id
        self.body = body


class Client:
    """Minimal Bearer-authenticated client for the Ion of Notes v2 API."""

    def __init__(self, base_url: str, token: str = "", version: str = API_VERSION, timeout: float = 30.0):
        if not base_url:
            raise ValueError("base_url is required")
        self.base_url = base_url.rstrip("/")
        self.token = token
        self.version = version
        self.timeout = timeout

    def request(
        self,
        method: str,
        path: str,
        body: Any = None,
        query: Optional[Mapping[str, Any]] = None,
        headers: Optional[Mapping[str, str]] = None,
    ) -> Any:
        url = self.base_url + path
        if query:
            pairs = {key: value for key, value in query.items() if value is not None and value != ""}
            if pairs:
                url += "?" + urllib.parse.urlencode(pairs)
        request_headers = {
            "Ion-Of-Notes-Version": self.version,
            "Accept": "application/json",
        }
        if self.token:
            request_headers["Authorization"] = f"Bearer {self.token}"
        if headers:
            request_headers.update(headers)
        data = None
        if body is not None:
            data = json.dumps(body).encode("utf-8")
            request_headers.setdefault("Content-Type", "application/json")
        request = urllib.request.Request(url, data=data, headers=request_headers, method=method)
        try:
            with urllib.request.urlopen(request, timeout=self.timeout) as response:
                raw = response.read().decode("utf-8")
                status = response.status
        except urllib.error.HTTPError as error:
            raw = error.read().decode("utf-8", errors="replace")
            status = error.code
        except urllib.error.URLError as error:
            raise IonApiError(0, "transport", str(error.reason)) from error
        payload: Any = None
        if raw:
            try:
                payload = json.loads(raw)
            except json.JSONDecodeError:
                payload = None
        if status < 200 or status >= 300:
            message = f"request failed ({status})"
            code = None
            request_id = None
            if isinstance(payload, dict):
                message = payload.get("message") or payload.get("error") or message
                code = payload.get("code")
                request_id = payload.get("request_id")
            raise IonApiError(status, code, str(message), request_id, payload)
        if isinstance(payload, dict) and "data" in payload:
            if payload.get("error"):
                raise IonApiError(status, None, str(payload["error"]), None, payload)
            return payload["data"]
        return payload

    def openapi(self) -> Dict[str, Any]:
        return self.request("GET", "/api/v2/openapi.json")

    def workspace(self) -> Dict[str, Any]:
        return self.request("GET", "/api/v2/workspace")

    def list_pages(self, page_size: int = 100, start_cursor: Optional[str] = None) -> Dict[str, Any]:
        return self.request(
            "GET",
            "/api/v2/pages",
            query={"page_size": page_size, "start_cursor": start_cursor},
        )

    def all_pages(self) -> List[Dict[str, Any]]:
        pages: List[Dict[str, Any]] = []
        cursor: Optional[str] = None
        while True:
            response = self.list_pages(start_cursor=cursor)
            pages.extend(response.get("results", []))
            cursor = response.get("next_cursor")
            if not cursor:
                return pages

    def get_page(self, page_id: str) -> Dict[str, Any]:
        return self.request("GET", f"/api/v2/pages/{urllib.parse.quote(page_id, safe='')}")

    def create_page(self, title: str, icon: str = "", parent: Optional[str] = None) -> Dict[str, Any]:
        return self.request(
            "POST",
            "/api/v2/pages",
            body={"title": title, "icon": icon, "parent": parent},
        )

    def update_page(self, page_id: str, page: Mapping[str, Any]) -> Dict[str, Any]:
        return self.request(
            "PATCH",
            f"/api/v2/pages/{urllib.parse.quote(page_id, safe='')}",
            body=page,
        )

    def search(self, query: str, page_size: int = 20, start_cursor: Optional[str] = None) -> Dict[str, Any]:
        return self.request(
            "GET",
            "/api/v2/search",
            query={"q": query, "page_size": page_size, "start_cursor": start_cursor},
        )

    def query_view(
        self,
        view_id: str,
        filter: Optional[Mapping[str, Any]] = None,
        sorts: Optional[Iterable[Mapping[str, Any]]] = None,
        page_size: int = 100,
        start_cursor: Optional[str] = None,
    ) -> Dict[str, Any]:
        payload: Dict[str, Any] = {}
        if filter is not None:
            payload["filter"] = filter
        if sorts is not None:
            payload["sorts"] = list(sorts)
        return self.request(
            "POST",
            f"/api/v2/views/{urllib.parse.quote(view_id, safe='')}/query",
            body=payload,
            query={"page_size": page_size, "start_cursor": start_cursor},
        )

    def list_databases(self) -> List[Dict[str, Any]]:
        return self.request("GET", "/api/v2/databases")

    def create_database(
        self,
        title: str,
        parent_page_id: Optional[str] = None,
        is_inline: bool = True,
    ) -> Dict[str, Any]:
        return self.request(
            "POST",
            "/api/v2/databases",
            body={"title": title, "parent_page_id": parent_page_id, "is_inline": is_inline},
        )

    def create_data_source(
        self, database_id: str, title: str, properties: Optional[Mapping[str, Any]] = None
    ) -> Dict[str, Any]:
        return self.request(
            "POST",
            f"/api/v2/databases/{urllib.parse.quote(database_id, safe='')}/data_sources",
            body={"title": title, "properties": dict(properties or {})},
        )

    def query_data_source(
        self, data_source_id: str, page_size: int = 100, start_cursor: Optional[str] = None
    ) -> Dict[str, Any]:
        return self.request(
            "POST",
            f"/api/v2/data_sources/{urllib.parse.quote(data_source_id, safe='')}/query",
            query={"page_size": page_size, "start_cursor": start_cursor},
        )

    def create_token(
        self, name: str, scopes: Iterable[str], expires_in_days: Optional[int] = None
    ) -> Dict[str, Any]:
        payload: Dict[str, Any] = {"name": name, "scopes": list(scopes)}
        if expires_in_days is not None:
            payload["expires_in_days"] = expires_in_days
        return self.request("POST", "/api/v2/auth/tokens", body=payload)

    def list_tokens(self) -> List[Dict[str, Any]]:
        return self.request("GET", "/api/v2/auth/tokens")

    def delete_token(self, token_id: str) -> str:
        return self.request(
            "DELETE", f"/api/v2/auth/tokens/{urllib.parse.quote(token_id, safe='')}"
        )

    def get_encrypted_vault(self) -> Dict[str, Any]:
        return self.request("GET", "/api/v2/e2ee/vault")

    def put_encrypted_vault(self, envelope: Mapping[str, Any]) -> Dict[str, Any]:
        return self.request("PUT", "/api/v2/e2ee/vault", body={"envelope": envelope})

    def delete_encrypted_vault(self) -> str:
        return self.request("DELETE", "/api/v2/e2ee/vault")
