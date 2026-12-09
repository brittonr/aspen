//! Canonical provenance values: the writers that produce records and receipts, and the readers
//! that parse them back.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) mod decode;
pub(super) mod encode;
