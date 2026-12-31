//! Re-export of the server-owned mutation identity contract (spec 0692).
//!
//! The types live in `ion-server` so persistence adapters and server routes
//! share one compiler-enforced contract; this module preserves the historical
//! `crate::cluster::mutations` path.

pub use ion_server::CommittedMutationResource;
pub use ion_server::{ClusterMutationIdentity, ClusterMutationOutcome};
