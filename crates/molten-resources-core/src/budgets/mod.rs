//! Runtime limit admission: a profile with its overrides, checked against compiled hard caps and
//! unit coherence, with a receipt that binds the selected limits and the profile identity.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod defaults;
mod guards;
mod model;
mod selection;
mod values;

pub use defaults::*;
use guards::*;
pub use model::*;
use molten_preserves_core::bounded::VecSink;
use molten_preserves_core::build::*;
pub use selection::*;
use values::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;

pub const RUNTIME_LIMIT_PROFILE_SCHEMA: &str = "molten.resources.runtime-limit-profile.v1";
pub const RUNTIME_LIMIT_ADMISSION_SCHEMA: &str = "molten.resources.runtime-limit-admission.v1";
