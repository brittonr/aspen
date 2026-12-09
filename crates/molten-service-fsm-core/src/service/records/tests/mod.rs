//! Service record tests: byte parity with the shell, round trips, variants, explicit-boundary
//! denials and the bounded manifest property.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod canonical;
mod cases;
mod denials;
mod fixtures;
mod parity;
mod properties;
