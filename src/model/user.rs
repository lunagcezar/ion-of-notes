//! User DTOs re-exported from the shared model::dto boundary.
//!
//! The types live in `model/dto/user.rs` (spec-376); this facade keeps the
//! historical `model::user`/`model` re-export paths stable.

pub use super::dto::user::{
    Bot, BotOwner, Person, ProfileAvatar, UserDto, UserRef, UserType, WorkspaceLimits,
};
