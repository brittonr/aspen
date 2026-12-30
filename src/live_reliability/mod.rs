//! Product-owned bounded black-box service-registry reliability adapter.
//! Live observations are supporting evidence only; production remains unadmitted.

pub mod authority;
pub mod campaign;
#[path = "public/mod.rs"]
mod facade;
#[path = "import.rs"]
mod ingest;
mod model;

pub use self::facade::client;
pub use self::facade::protocol;
pub use self::ingest::checker;
pub use self::ingest::comparison;
pub use self::ingest::evidence;
pub use self::ingest::evidenceproof;
pub use self::ingest::intake;
pub use self::model::fault;
pub use self::model::generator;
pub use self::model::history;
pub use self::model::profile;
pub mod readiness;
pub mod service;
