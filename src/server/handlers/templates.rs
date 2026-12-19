//! Workspace custom templates and search (spec-358).

use super::super::error::{HandlerResult, fail, ok};
use super::super::response::{json, query_value, v2_error};
use super::super::{ApiRequest, ApiResponse, Connection, Envelope, Method, WorkspaceServer};
use crate::collab::ChangeOp;
use crate::model::{CustomTemplate, Page, now_iso};
use serde::Deserialize;

use super::super::contract::CODE_VALIDATION_ERROR;

#[derive(Deserialize)]
struct CreateTemplateInput {
    name: String,
    #[serde(default)]
    description: String,
    page_id: String,
}

impl WorkspaceServer {
    pub(in crate::server) fn handle_v2_templates(
        &mut self,
        request: &ApiRequest,
        path: &str,
        query: &str,
        request_id: &str,
        connection: &Connection,
    ) -> HandlerResult<Option<ApiResponse>> {
        if path == "/api/v2/templates" && request.method == Method::Get {
            let query = query_value(query, "q");
            let mut templates: Vec<CustomTemplate> = self
                .workspace
                .settings
                .custom_templates
                .iter()
                .filter(|template| template.matches_query(&query))
                .cloned()
                .collect();
            templates.sort_by_key(|template| template.name.to_lowercase());
            return ok(json(200, Envelope::ok(templates)));
        }
        if path == "/api/v2/templates" && request.method == Method::Post {
            let input: CreateTemplateInput = super::super::error::body(request)?;
            let name = input.name.trim().to_string();
            if name.is_empty() || name.chars().count() > 100 || name.chars().any(char::is_control) {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "template name must be 1-100 printable characters",
                    request_id,
                    None,
                ));
            }
            if input.description.chars().count() > 500
                || input.description.chars().any(char::is_control)
            {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    "template description must be at most 500 printable characters",
                    request_id,
                    None,
                ));
            }
            let Some(page) = self.workspace.page(&input.page_id).cloned() else {
                return fail(v2_error(
                    404,
                    super::super::contract::CODE_NOT_FOUND,
                    "page not found",
                    request_id,
                    None,
                ));
            };
            if !self.can_write_page(connection, &input.page_id) {
                return fail(v2_error(
                    403,
                    super::super::contract::CODE_RESTRICTED_RESOURCE,
                    "write access to this page is not allowed",
                    request_id,
                    None,
                ));
            }
            let template = CustomTemplate {
                id: format!("tpl_{}", uuid::Uuid::new_v4().simple()),
                name,
                description: input.description.trim().to_string(),
                created_at: now_iso(),
                page,
            };
            self.workspace
                .settings
                .custom_templates
                .push(template.clone());
            if let Err(error) = self.write(ChangeOp::Create, "__templates__") {
                self.workspace
                    .settings
                    .custom_templates
                    .retain(|item| item.id != template.id);
                return fail(v2_error(
                    500,
                    super::super::contract::CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            return ok(json(201, Envelope::ok(template)));
        }
        if let Some(id) = path
            .strip_prefix("/api/v2/templates/")
            .and_then(|rest| rest.strip_suffix("/apply"))
            && request.method == Method::Post
        {
            if id.is_empty() || id.contains('/') {
                return Ok(None);
            }
            let Some(template) = self
                .workspace
                .settings
                .custom_templates
                .iter()
                .find(|template| template.id == id)
                .cloned()
            else {
                return fail(v2_error(
                    404,
                    super::super::contract::CODE_NOT_FOUND,
                    "template not found",
                    request_id,
                    None,
                ));
            };
            let page_id = uuid::Uuid::new_v4().to_string();
            let mut page: Page = template.apply(page_id.clone());
            page.created_by = self.current_actor();
            page.updated_at = crate::model::now_label();
            if let Err(error) = self.workspace.add_page(page.clone()) {
                return fail(v2_error(
                    400,
                    CODE_VALIDATION_ERROR,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            let actor = self.current_actor();
            self.collab.record_version(&page, &actor);
            if let Err(error) = self.write(ChangeOp::Create, &page_id) {
                let _ = self.workspace.remove_page(&page_id);
                return fail(v2_error(
                    500,
                    super::super::contract::CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            self.notify(super::super::events::DomainEvent::PageCreated {
                page_id: page.id.clone(),
                parent: None,
            });
            return ok(json(201, Envelope::ok(page)));
        }
        if let Some(id) = path.strip_prefix("/api/v2/templates/")
            && !id.is_empty()
            && !id.contains('/')
            && request.method == Method::Delete
        {
            let before = self.workspace.settings.custom_templates.len();
            self.workspace
                .settings
                .custom_templates
                .retain(|template| template.id != id);
            if self.workspace.settings.custom_templates.len() == before {
                return fail(v2_error(
                    404,
                    super::super::contract::CODE_NOT_FOUND,
                    "template not found",
                    request_id,
                    None,
                ));
            }
            if let Err(error) = self.write(ChangeOp::Delete, "__templates__") {
                return fail(v2_error(
                    500,
                    super::super::contract::CODE_INTERNAL,
                    error.to_string(),
                    request_id,
                    None,
                ));
            }
            return ok(json(200, Envelope::ok("removed")));
        }
        Ok(None)
    }
}
