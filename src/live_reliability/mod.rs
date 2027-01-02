//! Product-owned bounded black-box service-registry reliability adapter.
//! Live observations are supporting evidence only; production remains unadmitted.

pub mod authority;
pub mod campaign;
#[path = "public/mod.rs"]
mod facade;
#[path = "import.rs"]
mod ingest;
mod model;

mod facade_exports {
    pub use super::facade::client;
    pub use super::facade::protocol;
    pub use super::ingest::checker;
    pub use super::ingest::comparison;
    pub use super::ingest::evidence;
    pub use super::ingest::evidenceproof;
    pub use super::ingest::intake;
    pub use super::model::fault;
    pub use super::model::generator;
    pub use super::model::history;
    pub use super::model::profile;
}

pub use self::facade_exports::*;
pub mod readiness;
pub mod service;
