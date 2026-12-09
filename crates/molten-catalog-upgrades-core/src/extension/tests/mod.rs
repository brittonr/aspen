//! Plugin kernel tests: parity pins against the pre-extraction shell, and positive and negative
//! admission, hostcall, contract, and lifecycle cases.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod aid;
mod calls;
mod journey;
mod pacts;
mod pins;
mod states;
