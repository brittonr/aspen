#[path = "grep/catalog.rs"]
mod catalog;
#[path = "grep/checks.rs"]
mod checks;
#[path = "grep/identity.rs"]
mod identity;
#[path = "grep/profile.rs"]
mod profile;

pub use self::catalog::*;
use self::checks::*;
pub use self::identity::*;
pub use self::profile::*;

#[cfg(test)]
#[path = "grep/tests/mod.rs"]
mod tests;
