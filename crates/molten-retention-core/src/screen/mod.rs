//! Evidence screening for destructive retention actions: typed evidence admissions, the
//! destructive evidence summary, admission of referenced evidence and remote clearances, and the
//! destructive admission decision.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod consent;
pub mod dossier;
pub mod gatekeeper;
pub mod sift;
