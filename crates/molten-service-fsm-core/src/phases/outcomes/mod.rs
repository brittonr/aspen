//! Receipts of what happened to a running entity: turn-failure rollback and scope cleanup over
//! the dataspace kernel, monitor observations and supervisor restart decisions.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) mod rollback;
pub(crate) mod supervision;
