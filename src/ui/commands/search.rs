//! Commands owned by search.

#[derive(Debug, Clone)]
pub(in crate::ui) enum SearchCommand {
    OpenSearch,
    ToggleSearch,
    CloseSearch,
    SetSearchQuery(String),
    SetSearchSelected(usize),
    ToggleSearchTitleOnly,
    SetSearchCreatedBy(Option<String>),
    SetSearchIn(Option<String>),
    ToggleSearchHasComments,
}
