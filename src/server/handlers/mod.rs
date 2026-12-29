//! One module per v2 resource family. Each module adds inherent methods to
//! `WorkspaceServer`; the route adapters in `server::routes` call them.

mod blocks;
mod comments;
mod crdt;
mod databases;
mod devices;
mod encrypted_pages;
mod lists;
mod media;
mod mls;
mod shared;
mod templates;
mod user_file;
mod views;
