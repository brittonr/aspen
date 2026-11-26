//! Receipts of what happened to a running entity: turn-failure rollback and scope cleanup over
//! the dataspace kernel, monitor observations and supervisor restart decisions.

pub(crate) mod rollback;
pub(crate) mod supervision;
