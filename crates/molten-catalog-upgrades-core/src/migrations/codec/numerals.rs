//! The decimal text of an arbitrary-width integer, as the `preserves` crate's out-of-range
//! diagnostic rendered it inside the shell's `u64` denials.

use molten_preserves_core::model::signed::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

pub(crate) fn decimal(integer: &PackedInteger) -> String {
    integer.to_decimal_string()
}
