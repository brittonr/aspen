//! Pure execution-snapshot profile, compatibility, restore, and clone planning.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod identity;
mod model;
mod operation;
mod validation;

pub use identity::*;
pub use model::*;
pub use operation::*;
pub use validation::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CurrentAdmission {
    Denied,
    Admitted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum RootEquality {
    Different,
    Equal,
}

#[cfg(test)]
mod tests;
