//! Declarative resource records — canonical identity, metadata, status conditions, owner refs,
//! finalizers, and deletion gates.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod encode;
mod model;
mod rules;
mod teardown;

pub use encode::*;
pub use model::*;
use molten_preserves_core::build::*;
pub use rules::*;
pub use teardown::*;

use crate::checks::*;
use crate::codec::*;
use crate::refusal::*;

pub const MAX_LABEL_COUNT: usize = 256;
pub const MAX_ANNOTATION_COUNT: usize = 1024;
pub const MAX_LABEL_KEY_LENGTH: usize = 256;
pub const MAX_LABEL_VALUE_LENGTH: usize = 1024;
pub const MAX_ANNOTATION_KEY_LENGTH: usize = 512;
pub const MAX_ANNOTATION_VALUE_LENGTH: usize = 4096;
pub const MAX_SCOPED_NAME_LENGTH: usize = 512;
pub const MAX_OWNER_REFS: usize = 64;
pub const MAX_FINALIZERS: usize = 64;
pub const MAX_EVIDENCE_REFS: usize = 256;
/// Every caller-supplied deletion-gate fact is bounded like an annotation value.
pub const MAX_DELETION_FACT_BYTES: usize = MAX_ANNOTATION_VALUE_LENGTH;
const _: () = assert!(MAX_LABEL_COUNT > 0);
const _: () = assert!(MAX_ANNOTATION_COUNT > 0);
const _: () = assert!(MAX_OWNER_REFS > 0);
const _: () = assert!(MAX_FINALIZERS > 0);
