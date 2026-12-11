//! The lifecycle state machine: the relation and action-target matrix, reachability and terminal
//! proofs, and transition receipt identity and tamper detection.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod identity;
mod proofs;
mod transitions;

use super::*;
