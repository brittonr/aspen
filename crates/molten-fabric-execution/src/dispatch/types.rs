//! Core placement, execution, failover, and quarantine types for [`super::ClusterActorRouter`].

#[path = "types/model.rs"]
mod model;
#[path = "types/outcomes.rs"]
mod outcomes;

pub use self::model::*;
pub use self::outcomes::*;
