//! Database, data-source and page-property v2 route use cases.

use super::super::authorization::ResourceAccess;
use super::super::contract::{
    CODE_INTERNAL, CODE_INVALID_JSON, CODE_NOT_FOUND, CODE_RESTRICTED_RESOURCE,
    CODE_VALIDATION_ERROR,
};
use super::super::error::{HandlerError, HandlerResult, fail, ok};
use super::super::pagination::{PageRequest, page_window};
use super::super::response::{json, parse_body, v2_error, v2_list_response};
use super::super::{
    ApiRequest, ApiResponse, Connection, Envelope, ListResponse, Method, WorkspaceServer,
};
use crate::collab::ChangeOp;
use crate::model::{
    DataSource, DataSourceInput, DataSourceRef, Database, DatabaseInput, PagePropertiesInput,
    ParentDto, RichText, now_iso, now_label,
};

impl WorkspaceServer {
    pub(in crate::server) fn handle_v2_database(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        // Page properties: /api/v2/pages/{id}/properties
        if let Some(page_id) = path
            .strip_prefix("/api/v2/pages/")
            .and_then(|rest| rest.strip_suffix("/properties"))
            && !page_id.is_empty()
            && request.method == Method::Get
        {
            let Some(page) = self.workspace.page_or_row(page_id) else {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "page not found",
                    request_id,
                    None,
                ));
            };
            ensure_page_access(self, connection, page_id, ResourceAccess::Read)?;
            return ok(json(200, Envelope::ok(page.properties.clone())));
        }

        // Page property write: /api/v2/pages/{id}/properties
        if let Some(page_id) = path
            .strip_prefix("/api/v2/pages/")
            .and_then(|rest| rest.strip_suffix("/properties"))
            && !page_id.is_empty()
            && request.method == Method::Patch
        {
            let input = match parse_body::<PagePropertiesInput>(request) {
                Ok(input) => input,
                Err(message) => {
                    return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                }
            };
            ensure_page_access(self, connection, page_id, ResourceAccess::Write)?;
            let dto = {
                let Some(page) = self.workspace.page_or_row_mut(page_id) else {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "page not found",
                        request_id,
                        None,
                    ));
                };
                for (key, property) in input.properties {
                    page.properties.insert(key, property);
                }
                page.updated_at = now_label();
                page.clone()
            };
            if let Err(error) = self.write_page(ChangeOp::Update, page_id) {
                return fail(v2_error(
                    500,
                    CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            self.notify(super::super::events::DomainEvent::PagePropertiesUpdated {
                page_id: page_id.to_string(),
            });
            return ok(json(200, Envelope::ok(dto)));
        }

        // Page property item: /api/v2/pages/{id}/properties/{property_id}
        if let Some(rest) = path.strip_prefix("/api/v2/pages/")
            && let Some((page_id, property_id)) = rest.split_once("/properties/")
            && !page_id.is_empty()
            && !property_id.is_empty()
            && request.method == Method::Get
        {
            let Some(page) = self.workspace.page_or_row(page_id) else {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "page not found",
                    request_id,
                    None,
                ));
            };
            ensure_page_access(self, connection, page_id, ResourceAccess::Read)?;
            let Some(property) = page.properties.get(property_id).or_else(|| {
                page.properties
                    .values()
                    .find(|property| property.id == property_id)
            }) else {
                return fail(v2_error(
                    404,
                    CODE_NOT_FOUND,
                    "property not found",
                    request_id,
                    None,
                ));
            };
            let page_request = match PageRequest::from_query(query) {
                Ok(page) => page,
                Err(error) => {
                    return fail(v2_error(
                        400,
                        error.code(),
                        error.message(),
                        request_id,
                        None,
                    ));
                }
            };
            let items = property.items();
            let sort = format!("page_property:{page_id}:{property_id}");
            return ok(v2_list_response(
                items,
                &page_request,
                &sort,
                "property_item",
                request_id,
            ));
        }

        let database_rest = path.strip_prefix("/api/v2/databases/");
        let data_source_rest = path.strip_prefix("/api/v2/data_sources/");

        match (request.method, path, database_rest, data_source_rest) {
            (Method::Get, "/api/v2/databases", _, _) => {
                let databases: Vec<Database> = self
                    .workspace
                    .databases
                    .iter()
                    .filter(|database| {
                        self.can_access_resource(
                            connection,
                            self.page_for_database(&database.id).as_deref(),
                            ResourceAccess::Read,
                        )
                    })
                    .cloned()
                    .collect();
                ok(json(200, Envelope::ok(databases)))
            }
            (Method::Post, "/api/v2/databases", _, _) => {
                let input = match parse_body::<DatabaseInput>(request) {
                    Ok(input) => input,
                    Err(message) => {
                        return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                    }
                };
                match input.parent_page_id.as_deref() {
                    Some(page_id) => {
                        ensure_page_access(self, connection, page_id, ResourceAccess::Write)?
                    }
                    None => {
                        if !self.is_owner(connection) {
                            return Err(HandlerError::owner_only(
                                "workspace-level databases require owner access",
                            ));
                        }
                    }
                }
                if input.title.trim().is_empty() {
                    return fail(v2_error(
                        400,
                        CODE_VALIDATION_ERROR,
                        "database title must not be empty",
                        request_id,
                        None,
                    ));
                }
                let now = now_iso();
                let database = Database {
                    id: format!("db-{}", uuid::Uuid::new_v4()),
                    title: vec![RichText::text(input.title)],
                    data_sources: Vec::new(),
                    parent: input
                        .parent_page_id
                        .map_or(ParentDto::Workspace { workspace: true }, |page_id| {
                            ParentDto::Page { page_id }
                        }),
                    is_inline: input.is_inline,
                    created_time: now.clone(),
                    created_by: None,
                    last_edited_time: now,
                    last_edited_by: None,
                    in_trash: false,
                    url: String::new(),
                };
                self.workspace.databases.push(database.clone());
                if let Err(error) = self.write(ChangeOp::Create, "__database__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                self.notify(super::super::events::DomainEvent::DatabaseCreated {
                    database_id: database.id.clone(),
                });
                ok(json(201, Envelope::ok(database)))
            }
            (Method::Get, _, Some(id), _) if !id.is_empty() && !id.contains('/') => {
                ensure_database_access(self, connection, id, ResourceAccess::Read)?;
                match self.workspace.database(id) {
                    Some(database) => ok(json(200, Envelope::ok(database.clone()))),
                    None => fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "database not found",
                        request_id,
                        None,
                    )),
                }
            }
            (Method::Patch, _, Some(id), _) if !id.is_empty() && !id.contains('/') => {
                ensure_database_access(self, connection, id, ResourceAccess::Write)?;
                let input = match parse_body::<DatabaseInput>(request) {
                    Ok(input) => input,
                    Err(message) => {
                        return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                    }
                };
                if let Some(page_id) = input.parent_page_id.as_deref() {
                    if self.workspace.page(page_id).is_none() {
                        return fail(v2_error(
                            404,
                            CODE_NOT_FOUND,
                            "destination page not found",
                            request_id,
                            None,
                        ));
                    }
                    // A parent change moves the database to another page, so
                    // the destination needs its own write check (spec-138).
                    if !self.can_write_page(connection, page_id) {
                        return fail(v2_error(
                            403,
                            CODE_RESTRICTED_RESOURCE,
                            "write access to the destination page is not allowed",
                            request_id,
                            None,
                        ));
                    }
                }
                let dto = {
                    let Some(database) = self.workspace.database_mut(id) else {
                        return fail(v2_error(
                            404,
                            CODE_NOT_FOUND,
                            "database not found",
                            request_id,
                            None,
                        ));
                    };
                    if !input.title.trim().is_empty() {
                        database.title = vec![RichText::text(input.title)];
                    }
                    database.is_inline = input.is_inline;
                    if let Some(page_id) = input.parent_page_id {
                        database.parent = ParentDto::Page { page_id };
                    }
                    database.last_edited_time = now_iso();
                    database.clone()
                };
                if let Err(error) = self.write(ChangeOp::Update, "__database__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                self.notify(super::super::events::DomainEvent::DatabaseUpdated {
                    database_id: dto.id.clone(),
                });
                ok(json(200, Envelope::ok(dto)))
            }
            (Method::Delete, _, Some(id), _) if !id.is_empty() && !id.contains('/') => {
                ensure_database_access(self, connection, id, ResourceAccess::Write)?;
                let dto = {
                    let Some(database) = self.workspace.database_mut(id) else {
                        return fail(v2_error(
                            404,
                            CODE_NOT_FOUND,
                            "database not found",
                            request_id,
                            None,
                        ));
                    };
                    database.in_trash = true;
                    database.last_edited_time = now_iso();
                    database.clone()
                };
                if let Err(error) = self.write(ChangeOp::Delete, "__database__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                self.notify(super::super::events::DomainEvent::DatabaseDeleted {
                    database_id: dto.id.clone(),
                });
                ok(json(200, Envelope::ok(dto)))
            }
            (Method::Get, _, Some(id), _) if id.ends_with("/data_sources") => {
                let database_id = id.trim_end_matches("/data_sources");
                ensure_database_access(self, connection, database_id, ResourceAccess::Read)?;
                let Some(database) = self.workspace.database(database_id) else {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "database not found",
                        request_id,
                        None,
                    ));
                };
                let sources: Vec<DataSource> = self
                    .workspace
                    .data_sources
                    .iter()
                    .filter(|data_source| {
                        matches!(
                            &data_source.parent,
                            ParentDto::Database { database_id: parent } if parent == database_id
                        )
                    })
                    .cloned()
                    .collect();
                let _ = database;
                ok(json(200, Envelope::ok(sources)))
            }
            (Method::Post, _, Some(id), _) if id.ends_with("/data_sources") => {
                let database_id = id.trim_end_matches("/data_sources");
                ensure_database_access(self, connection, database_id, ResourceAccess::Write)?;
                let Some(database) = self.workspace.database(database_id).cloned() else {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "database not found",
                        request_id,
                        None,
                    ));
                };
                let input = match parse_body::<DataSourceInput>(request) {
                    Ok(input) => input,
                    Err(message) => {
                        return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                    }
                };
                let now = now_iso();
                let title = if input.title.trim().is_empty() {
                    "Data source".to_string()
                } else {
                    input.title
                };
                let data_source = DataSource {
                    id: format!("ds-{}", uuid::Uuid::new_v4()),
                    title: vec![RichText::text(title)],
                    properties: input.properties,
                    parent: ParentDto::Database {
                        database_id: database_id.to_string(),
                    },
                    database_parent: database.parent.clone(),
                    rows: Vec::new(),
                    created_time: now.clone(),
                    created_by: None,
                    last_edited_time: now,
                    last_edited_by: None,
                    in_trash: false,
                };
                self.workspace.data_sources.push(data_source.clone());
                if let Some(database) = self.workspace.database_mut(database_id) {
                    database.data_sources.push(DataSourceRef {
                        id: data_source.id.clone(),
                        name: data_source
                            .title
                            .iter()
                            .map(RichText::plain_text)
                            .collect::<Vec<_>>()
                            .join(""),
                    });
                    database.last_edited_time = now_iso();
                }
                if let Err(error) = self.write(ChangeOp::Create, "__data_source__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                ok(json(201, Envelope::ok(data_source)))
            }
            (Method::Get, _, _, Some(id)) if !id.is_empty() && !id.contains('/') => {
                ensure_data_source_access(self, connection, id, ResourceAccess::Read)?;
                match self.workspace.data_source(id) {
                    Some(data_source) => ok(json(200, Envelope::ok(data_source.clone()))),
                    None => fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "data source not found",
                        request_id,
                        None,
                    )),
                }
            }
            (Method::Patch, _, _, Some(id)) if !id.is_empty() && !id.contains('/') => {
                ensure_data_source_access(self, connection, id, ResourceAccess::Write)?;
                let input = match parse_body::<DataSourceInput>(request) {
                    Ok(input) => input,
                    Err(message) => {
                        return fail(v2_error(400, CODE_INVALID_JSON, message, request_id, None));
                    }
                };
                let dto = {
                    let Some(data_source) = self.workspace.data_source_mut(id) else {
                        return fail(v2_error(
                            404,
                            CODE_NOT_FOUND,
                            "data source not found",
                            request_id,
                            None,
                        ));
                    };
                    if !input.title.trim().is_empty() {
                        data_source.title = vec![RichText::text(input.title)];
                    }
                    if !input.properties.is_empty() {
                        data_source.properties = input.properties;
                    }
                    data_source.last_edited_time = now_iso();
                    data_source.clone()
                };
                if let Err(error) = self.write(ChangeOp::Update, "__data_source__") {
                    return fail(v2_error(
                        500,
                        CODE_INTERNAL,
                        error.to_string(),
                        request_id,
                        None,
                    ));
                }
                ok(json(200, Envelope::ok(dto)))
            }
            (Method::Post, _, _, Some(id)) if id.ends_with("/query") => {
                let data_source_id = id.trim_end_matches("/query");
                ensure_data_source_access(self, connection, data_source_id, ResourceAccess::Read)?;
                let Some(data_source) = self.workspace.data_source(data_source_id) else {
                    return fail(v2_error(
                        404,
                        CODE_NOT_FOUND,
                        "data source not found",
                        request_id,
                        None,
                    ));
                };
                let page_request = match PageRequest::from_query(query) {
                    Ok(page) => page,
                    Err(error) => {
                        return fail(v2_error(
                            400,
                            error.code(),
                            error.message(),
                            request_id,
                            None,
                        ));
                    }
                };
                let sort = format!("data_source_rows:{data_source_id}");
                let window = match page_window(&page_request, &sort, data_source.rows.len()) {
                    Ok(window) => window,
                    Err(error) => {
                        return fail(v2_error(
                            400,
                            error.code(),
                            error.message(),
                            request_id,
                            None,
                        ));
                    }
                };
                let rows = data_source.rows[window.start..window.end].to_vec();
                ok(json(
                    200,
                    Envelope::ok(ListResponse::new(
                        "page",
                        rows,
                        window.has_more,
                        window.next_cursor,
                    )),
                ))
            }
            _ => Ok(None),
        }
    }
}

fn ensure_page_access(
    server: &WorkspaceServer,
    connection: &Connection,
    page_id: &str,
    access: ResourceAccess,
) -> Result<(), HandlerError> {
    if server.can_access_resource(connection, Some(page_id), access) {
        return Ok(());
    }
    let required = access_name(access);
    Err(HandlerError::restricted(
        format!("{required} access to this page is not allowed"),
        page_id,
        required,
    ))
}

fn ensure_database_access(
    server: &WorkspaceServer,
    connection: &Connection,
    database_id: &str,
    access: ResourceAccess,
) -> Result<(), HandlerError> {
    ensure_resource_access(
        server,
        connection,
        server.page_for_database(database_id),
        access,
        "database",
    )
}

fn ensure_data_source_access(
    server: &WorkspaceServer,
    connection: &Connection,
    data_source_id: &str,
    access: ResourceAccess,
) -> Result<(), HandlerError> {
    ensure_resource_access(
        server,
        connection,
        server.page_for_data_source(data_source_id),
        access,
        "data source",
    )
}

fn ensure_resource_access(
    server: &WorkspaceServer,
    connection: &Connection,
    page: Option<String>,
    access: ResourceAccess,
    kind: &str,
) -> Result<(), HandlerError> {
    if server.can_access_resource(connection, page.as_deref(), access) {
        return Ok(());
    }
    let required = access_name(access);
    match page {
        Some(page_id) => Err(HandlerError::restricted(
            format!("{required} access to this {kind}'s page is not allowed"),
            &page_id,
            required,
        )),
        None => Err(HandlerError::owner_only(format!(
            "workspace-level {kind} administration requires owner access"
        ))),
    }
}

fn access_name(access: ResourceAccess) -> &'static str {
    match access {
        ResourceAccess::Read => "read",
        ResourceAccess::Write => "write",
    }
}
