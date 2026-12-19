use super::*;
use crate::model::CustomTemplate;

impl<A: RequestTransport> Client<A> {
    pub fn list_templates_v2(&mut self, query: &str) -> Result<Vec<CustomTemplate>, ClientError> {
        let path = if query.trim().is_empty() {
            "/api/v2/templates".to_string()
        } else {
            format!("/api/v2/templates?q={}", url_encode(query))
        };
        let request = self.v2_request(Method::Get, path, None)?;
        self.call_v2(request)
    }

    pub fn create_template_v2(
        &mut self,
        name: &str,
        description: &str,
        page_id: &str,
    ) -> Result<CustomTemplate, ClientError> {
        let body = serde_json::json!({
            "name": name,
            "description": description,
            "page_id": page_id,
        })
        .to_string();
        let request = self.v2_request(Method::Post, "/api/v2/templates", Some(body))?;
        self.call_v2(request)
    }

    pub fn apply_template_v2(&mut self, id: &str) -> Result<Page, ClientError> {
        let request =
            self.v2_request(Method::Post, format!("/api/v2/templates/{id}/apply"), None)?;
        self.call_v2(request)
    }

    pub fn delete_template_v2(&mut self, id: &str) -> Result<String, ClientError> {
        let request = self.v2_request(Method::Delete, format!("/api/v2/templates/{id}"), None)?;
        self.call_v2(request)
    }
}
