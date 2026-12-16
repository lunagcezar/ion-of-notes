//! Apply local and remote search through one request lifecycle.

use crate::model::SearchResult;
use crate::ui::remote_worker::RemoteCommand;
use std::sync::Arc;
use std::time::Duration;

use super::super::app::NotionApp;

impl NotionApp {
    pub(in crate::ui) fn refresh_search(&mut self, ctx: &egui::Context, now: f64) {
        if !self.search.open {
            return;
        }
        let query = &self.search.query;
        let version = self.workspace.version;
        if self.search.cache.is_ready(query, version) {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(250));
        if !self.search.cache.begin(query, version, now) {
            return;
        }
        let query = query.clone();
        let result = if query.trim().is_empty() {
            Ok(self
                .workspace
                .pages
                .iter()
                .take(6)
                .map(|page| SearchResult {
                    page_id: page.id.clone(),
                    page_title: page.title.clone(),
                    snippet: page.plain_text(),
                    score: 0,
                })
                .collect())
        } else if let Some(worker) = &self.remote.worker {
            if !worker.send(RemoteCommand::Search {
                query: query.clone(),
                version,
            }) {
                self.search.cache.finish(&query, version, false, now);
            }
            return;
        } else {
            self.client
                .search(&query)
                .map_err(|error| error.to_string())
        };
        self.finish_search(&query, version, result, now);
    }

    pub(super) fn finish_search(
        &mut self,
        query: &str,
        version: u64,
        result: Result<Vec<SearchResult>, String>,
        now: f64,
    ) {
        if self
            .search
            .cache
            .finish(query, version, result.is_ok(), now)
            && let Ok(results) = result
        {
            self.search.results = Arc::new(results);
            self.search.selected = 0;
        }
    }

    pub(super) fn current_search_results(&self) -> Option<&Arc<Vec<SearchResult>>> {
        self.search
            .cache
            .is_ready(&self.search.query, self.workspace.version)
            .then_some(&self.search.results)
    }
}
