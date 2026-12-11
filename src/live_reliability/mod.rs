//! Product-owned bounded black-box service-registry reliability adapter.
//! Live observations are supporting evidence only; production remains unadmitted.

pub mod authority;
pub mod campaign;
mod import;
mod model;
mod public;

pub use self::import::checker;
pub use self::import::comparison;
pub use self::import::evidence;
pub use self::import::evidenceproof;
pub use self::import::intake;
pub use self::model::fault;
pub use self::model::generator;
pub use self::model::history;
pub use self::model::profile;
pub use self::public::client;
pub use self::public::protocol;
pub mod readiness;
pub mod service;
