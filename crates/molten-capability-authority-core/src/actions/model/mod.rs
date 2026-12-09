//! Effect records: manifests, profiles, requests, responses, binding receipts, handler bindings,
//! handles, compound profiles, dynamic operations, and profile admission and replay bindings.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod composite;
mod handles;
mod profiles;
mod records;

pub use composite::*;
pub use handles::*;
pub use profiles::*;
pub use records::*;
