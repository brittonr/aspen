//! Decimal rendering of arbitrary-width packed integers, for the `preserves` crate's
//! `The value {decimal} is out of range` text the shell embedded in its u64 denials.

use molten_preserves_core::model::signed::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The decimal text of an arbitrary-width signed integer.
pub fn integer_decimal(integer: &PackedInteger) -> String {
    integer.to_decimal_string()
}
