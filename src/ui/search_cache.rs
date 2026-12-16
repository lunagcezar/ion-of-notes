//! Request and cache lifecycle for the desktop search.

const RETRY_DELAY_SECONDS: f64 = 1.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchCache {
    ready: Option<(String, u64)>,
    pending: Option<(String, u64)>,
    retry_after: Option<((String, u64), f64)>,
}

impl SearchCache {
    pub fn is_ready(&self, query: &str, version: u64) -> bool {
        self.ready
            .as_ref()
            .is_some_and(|key| matches_key(key, query, version))
    }

    /// Reserve the worker for an uncached query and workspace version.
    pub fn begin(&mut self, query: &str, version: u64, now: f64) -> bool {
        if self.pending.is_some()
            || self.is_ready(query, version)
            || self
                .retry_after
                .as_ref()
                .is_some_and(|(key, until)| matches_key(key, query, version) && now < *until)
        {
            return false;
        }
        self.pending = Some((query.to_owned(), version));
        true
    }

    /// Accept only a matching response. Failed requests remain retryable.
    pub fn finish(&mut self, query: &str, version: u64, success: bool, now: f64) -> bool {
        if !self
            .pending
            .as_ref()
            .is_some_and(|key| matches_key(key, query, version))
        {
            return false;
        }
        let key = self.pending.take().expect("matched pending search");
        if success {
            self.ready = Some(key);
            self.retry_after = None;
        } else {
            self.retry_after = Some((key, now + RETRY_DELAY_SECONDS));
        }
        success
    }
}

fn matches_key(key: &(String, u64), query: &str, version: u64) -> bool {
    key.0 == query && key.1 == version
}
