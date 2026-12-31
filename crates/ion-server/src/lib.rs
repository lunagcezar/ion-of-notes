//! Server application contracts: declarative route policy, capabilities and
//! generated OpenAPI document (spec 0659). Full state/usecase orchestration
//! remains in the root crate until storage/sync boundaries stabilize.

pub mod capabilities;
pub mod mutation;
pub mod openapi;
pub mod policy;

pub use mutation::{ClusterMutationIdentity, ClusterMutationOutcome, CommittedMutationResource};
