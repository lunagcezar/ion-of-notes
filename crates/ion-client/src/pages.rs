use super::*;

impl<A: RequestTransport> Client<A> {
    pub fn workspace(&mut self) -> Result<Workspace, ClientError> {
        self.call(ApiRequest::new(Method::Get, "/api/workspace", None))
    }

    pub fn replace_workspace(&mut self, workspace: &Workspace) -> Result<Workspace, ClientError> {
        let body = encode_body(workspace)?;
        self.call(ApiRequest::new(Method::Put, "/api/workspace", Some(body)))
    }

    pub fn list_pages(&mut self) -> Result<Vec<PageSummary>, ClientError> {
        self.call(ApiRequest::new(Method::Get, "/api/pages", None))
    }

    pub fn get_page(&mut self, id: &str) -> Result<Page, ClientError> {
        self.call(ApiRequest::new(
            Method::Get,
            format!("/api/pages/{id}"),
            None,
        ))
    }

    pub fn create_page(&mut self, draft: &PageDraft) -> Result<Page, ClientError> {
        let body = encode_body(draft)?;
        self.call(ApiRequest::new(Method::Post, "/api/pages", Some(body)))
    }

    /// Publish a complete import without replacing existing pages.
    pub fn import_pages(&mut self, pages: &[Page]) -> Result<Vec<Page>, ClientError> {
        let body = encode_body(&pages)?;
        if body.len() > 2 * 1024 * 1024 {
            return Err(ClientError::Encode(
                "The converted pages exceed the 2 MiB request limit. Import fewer pages at once."
                    .to_string(),
            ));
        }
        self.call(ApiRequest::new(Method::Post, "/api/import", Some(body)))
    }

    pub fn update_page(&mut self, page: &Page) -> Result<Page, ClientError> {
        let body = encode_body(page)?;
        self.call(ApiRequest::new(
            Method::Patch,
            format!("/api/pages/{}", page.id),
            Some(body),
        ))
    }

    pub fn delete_page(&mut self, id: &str) -> Result<Vec<String>, ClientError> {
        self.call(ApiRequest::new(
            Method::Delete,
            format!("/api/pages/{id}"),
            None,
        ))
    }

    /// Newest-first snapshots recorded by the server (version history).
    pub fn page_versions(&mut self, id: &str) -> Result<Vec<PageVersion>, ClientError> {
        self.call(ApiRequest::new(
            Method::Get,
            format!("/api/pages/{id}/versions"),
            None,
        ))
    }

    pub fn search(&mut self, query: &str) -> Result<Vec<SearchResult>, ClientError> {
        let encoded = url_encode(query);
        self.call(ApiRequest::new(
            Method::Get,
            format!("/api/search?q={encoded}"),
            None,
        ))
    }

    // ---- decided collaborative API ---------------------------------------
    pub fn workspace_v2(&mut self) -> Result<Workspace, ClientError> {
        let request = self.v2_request(Method::Get, "/api/v2/workspace", None)?;
        self.call_v2(request)
    }

    /// Incremental confirmation after a save since the given workspace
    /// revision/collaboration cursor (spec 0809).
    pub fn workspace_confirmation_v2(
        &mut self,
        since: u64,
    ) -> Result<WorkspaceConfirmation, ClientError> {
        self.workspace_confirmation_since_v2(Some(since))
    }

    /// Incremental confirmation with an optional collaboration cursor. Without
    /// a known cursor the server compares from the retained change window and
    /// returns a reset flag when a full snapshot is required (spec 0809).
    pub fn workspace_confirmation_since_v2(
        &mut self,
        since: Option<u64>,
    ) -> Result<WorkspaceConfirmation, ClientError> {
        let path = match since {
            Some(since) => format!("/api/v2/workspace/confirmation?since={since}"),
            None => "/api/v2/workspace/confirmation".to_string(),
        };
        let request = self.v2_request(Method::Get, path, None)?;
        self.call_v2(request)
    }

    pub fn replace_workspace_v2(
        &mut self,
        workspace: &Workspace,
    ) -> Result<Workspace, ClientError> {
        let body = encode_body(workspace)?;
        let request = self.v2_request(Method::Put, "/api/v2/workspace", Some(body))?;
        self.call_v2(request)
    }

    pub fn list_pages_v2(&mut self) -> Result<Vec<PageSummary>, ClientError> {
        self.collect_all_v2("/api/v2/pages", 100)
    }

    pub fn list_pages_page_v2(
        &mut self,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<PageSummary>, ClientError> {
        self.list_page_v2("/api/v2/pages", page_size, cursor)
    }

    pub fn get_page_v2(&mut self, id: &str) -> Result<Page, ClientError> {
        let request = self.v2_request(Method::Get, format!("/api/v2/pages/{id}"), None)?;
        self.call_v2(request)
    }

    pub fn create_page_v2(&mut self, draft: &PageDraft) -> Result<Page, ClientError> {
        let body = encode_body(draft)?;
        let request = self.v2_request(Method::Post, "/api/v2/pages", Some(body))?;
        self.call_v2(request)
    }

    pub fn update_page_v2(&mut self, page: &Page) -> Result<Page, ClientError> {
        let body = encode_body(page)?;
        let request = self.v2_request(
            Method::Patch,
            format!("/api/v2/pages/{}", page.id),
            Some(body),
        )?;
        self.call_v2(request)
    }

    pub fn move_page_v2(&mut self, id: &str, parent: Option<&str>) -> Result<Page, ClientError> {
        let body = serde_json::json!({ "parent": parent }).to_string();
        let slots = [format!("page-parent:{id}")];
        let request = self.v2_request_with_slots(
            Method::Post,
            format!("/api/v2/pages/{id}/move"),
            Some(body),
            &slots,
        )?;
        self.call_v2(request)
    }

    pub fn duplicate_page_v2(&mut self, id: &str) -> Result<Page, ClientError> {
        let request =
            self.v2_request(Method::Post, format!("/api/v2/pages/{id}/duplicate"), None)?;
        self.call_v2(request)
    }

    pub fn trash_page_v2(&mut self, id: &str) -> Result<Vec<String>, ClientError> {
        let slots = [format!("page-lifecycle:{id}")];
        let request = self.v2_request_with_slots(
            Method::Post,
            format!("/api/v2/pages/{id}/trash"),
            None,
            &slots,
        )?;
        let affected: Vec<String> = self.call_v2(request)?;
        let affected_slots: Vec<String> = affected
            .iter()
            .map(|page_id| format!("page-lifecycle:{page_id}"))
            .collect();
        self.complete_pending_slots(&affected_slots);
        Ok(affected)
    }

    pub fn restore_page_v2(&mut self, id: &str) -> Result<Vec<String>, ClientError> {
        let slots = [format!("page-lifecycle:{id}")];
        let request = self.v2_request_with_slots(
            Method::Post,
            format!("/api/v2/pages/{id}/restore"),
            None,
            &slots,
        )?;
        let affected: Vec<String> = self.call_v2(request)?;
        let affected_slots: Vec<String> = affected
            .iter()
            .map(|page_id| format!("page-lifecycle:{page_id}"))
            .collect();
        self.complete_pending_slots(&affected_slots);
        Ok(affected)
    }

    pub fn reorder_pages_v2(&mut self, ids: &[String]) -> Result<Vec<String>, ClientError> {
        let body = serde_json::json!({ "ids": ids }).to_string();
        let slots = ["page-order".to_string()];
        let request =
            self.v2_request_with_slots(Method::Post, "/api/v2/pages/reorder", Some(body), &slots)?;
        self.call_v2(request)
    }

    pub fn delete_page_v2(&mut self, id: &str) -> Result<Vec<String>, ClientError> {
        let slots = [format!("page-lifecycle:{id}")];
        let request = self.v2_request_with_slots(
            Method::Delete,
            format!("/api/v2/pages/{id}"),
            None,
            &slots,
        )?;
        let removed: Vec<String> = self.call_v2(request)?;
        let removed_slots: Vec<String> = removed
            .iter()
            .map(|page_id| format!("page-lifecycle:{page_id}"))
            .collect();
        self.complete_pending_slots(&removed_slots);
        Ok(removed)
    }

    pub fn page_versions_v2(&mut self, id: &str) -> Result<Vec<PageVersion>, ClientError> {
        let path = format!("/api/v2/pages/{id}/versions");
        self.collect_all_v2(&path, 100)
    }

    pub fn page_versions_page_v2(
        &mut self,
        id: &str,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<PageVersion>, ClientError> {
        let path = format!("/api/v2/pages/{id}/versions");
        self.list_page_v2(&path, page_size, cursor)
    }

    pub fn search_v2(&mut self, query: &str) -> Result<Vec<SearchResult>, ClientError> {
        let path = format!("/api/v2/search?q={}", url_encode(query));
        self.collect_all_v2(&path, 100)
    }

    pub fn search_page_v2(
        &mut self,
        query: &str,
        page_size: u16,
        cursor: Option<&str>,
    ) -> Result<ListResponse<SearchResult>, ClientError> {
        let path = format!("/api/v2/search?q={}", url_encode(query));
        self.list_page_v2(&path, page_size, cursor)
    }
}
