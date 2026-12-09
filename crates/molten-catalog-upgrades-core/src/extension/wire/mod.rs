//! Record readers, admission rules, and value builders every plugin record shares.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod emit;
pub(crate) mod pick;
pub(crate) mod rule;
