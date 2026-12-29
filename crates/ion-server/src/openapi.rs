//! OpenAPI 3.1 document generated from the v2 route policy table (spec 587).

use serde_json::{Map, Value, json};

use crate::capabilities::route_policies;
use ion_contract::{Method, SUPPORTED_VERSIONS};

fn operation_id(method: Method, path: &str) -> String {
    if path == "/api/v2/openapi.json" && method == Method::Get {
        return "getOpenApi".to_string();
    }
    let mut parts = Vec::new();
    for segment in path
        .split('/')
        .filter(|segment| !segment.is_empty() && *segment != "api" && *segment != "v2")
    {
        let clean = segment
            .trim_matches(|ch: char| !ch.is_ascii_alphanumeric())
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|part| !part.is_empty())
            .map(|part| {
                let mut chars = part.chars();
                match chars.next() {
                    Some(first) => first.to_uppercase().chain(chars).collect::<String>(),
                    None => String::new(),
                }
            })
            .collect::<String>();
        if !clean.is_empty() {
            parts.push(clean);
        }
    }
    let method = method.as_str().to_ascii_lowercase();
    format!("{method}{}", parts.join(""))
}

fn tag_for_path(path: &str) -> &'static str {
    if path.contains("/databases") || path.contains("/data_sources") {
        "databases"
    } else if path.contains("/pages") || path.contains("/blocks") {
        "content"
    } else if path.contains("/comments") || path.contains("/users") {
        "comments"
    } else if path.contains("/views") {
        "views"
    } else if path.contains("/webhooks") {
        "webhooks"
    } else if path.contains("/media") || path.contains("/file_uploads") {
        "media"
    } else if path.contains("/auth") {
        "auth"
    } else if path.contains("/realtime") || path.contains("/crdt") {
        "realtime"
    } else {
        "workspace"
    }
}

fn envelope_schema() -> Value {
    json!({
        "type": "object",
        "required": ["data"],
        "properties": {
            "data": {},
            "error": { "type": ["string", "null"] }
        }
    })
}

/// The complete OpenAPI 3.1 document for the implemented v2 contract.
pub fn openapi_document() -> Value {
    let mut paths = Map::new();
    for policy in route_policies() {
        let path = policy.openapi_path();
        let entry = paths
            .entry(path.clone())
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(methods) = entry.as_object_mut() else {
            continue;
        };
        for method in policy.methods {
            let operation = json!({
                "operationId": operation_id(*method, &path),
                "summary": format!("{} {}", method.as_str(), policy.path),
                "tags": [tag_for_path(&path)],
                "description": format!(
                    "Policy-backed v2 route (capability: {:?}, owner-only: {}, page-scoped: {}).",
                    policy.capability, policy.owner_only, policy.page_scoped
                ),
                "security": [{ "bearerAuth": [] }],
                "x-ion-capability": format!("{:?}", policy.capability),
                "x-ion-owner-only": policy.owner_only,
                "x-ion-page-scoped": policy.page_scoped,
                "responses": {
                    "200": {
                        "description": "Successful response",
                        "content": {
                            "application/json": {
                                "schema": { "$ref": "#/components/schemas/Envelope" }
                            }
                        }
                    },
                    "400": {
                        "description": "Validation error",
                        "content": {
                            "application/json": {
                                "schema": { "$ref": "#/components/schemas/ApiError" }
                            }
                        }
                    },
                    "401": {
                        "description": "Authentication required",
                        "content": {
                            "application/json": {
                                "schema": { "$ref": "#/components/schemas/ApiError" }
                            }
                        }
                    },
                    "403": {
                        "description": "Permission denied",
                        "content": {
                            "application/json": {
                                "schema": { "$ref": "#/components/schemas/ApiError" }
                            }
                        }
                    },
                    "404": {
                        "description": "Not found",
                        "content": {
                            "application/json": {
                                "schema": { "$ref": "#/components/schemas/ApiError" }
                            }
                        }
                    }
                }
            });
            methods.insert(method.as_str().to_ascii_lowercase(), operation);
        }
    }

    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "ion-of-notes API",
            "version": env!("CARGO_PKG_VERSION"),
            "description": "Versioned v2 HTTP API. Send Ion-Of-Notes-Version and a Bearer session token or integration token. Responses use the data/error envelope; WebSocket realtime handshakes use single-use tickets.",
            "license": { "name": "AGPL-3.0-only" }
        },
        "servers": [{ "url": "/" }],
        "components": {
            "securitySchemes": {
                "bearerAuth": {
                    "type": "http",
                    "scheme": "bearer",
                    "bearerFormat": "opaque session or integration token"
                }
            },
            "parameters": {
                "IonVersion": {
                    "name": "Ion-Of-Notes-Version",
                    "in": "header",
                    "required": true,
                    "schema": { "type": "string", "enum": SUPPORTED_VERSIONS }
                }
            },
            "schemas": {
                "Envelope": envelope_schema(),
                "ApiError": {
                    "type": "object",
                    "required": ["status", "code", "message"],
                    "properties": {
                        "status": { "type": "integer" },
                        "code": { "type": "string" },
                        "message": { "type": "string" },
                        "request_id": { "type": ["string", "null"] }
                    }
                },
                "ListResponse": {
                    "type": "object",
                    "required": ["object", "results", "has_more"],
                    "properties": {
                        "object": { "type": "string" },
                        "results": { "type": "array", "items": {} },
                        "has_more": { "type": "boolean" },
                        "next_cursor": { "type": ["string", "null"] }
                    }
                },
                "Page": { "type": "object", "description": "A workspace page with blocks, properties and metadata." },
                "Block": { "type": "object", "description": "A content block with rich text, children and type-specific fields." },
                "Database": { "type": "object", "description": "An inline or workspace database container with data sources." },
                "DataSource": { "type": "object", "description": "A schema of typed properties and row pages." },
                "Property": { "type": "object", "description": "A typed property definition with configuration." },
                "View": { "type": "object", "description": "A persisted table, board, calendar or list view." },
                "Comment": { "type": "object", "description": "A page or block comment with anchors and reactions." }
            }
        },
        "paths": paths
    })
}
