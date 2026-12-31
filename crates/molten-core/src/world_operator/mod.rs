//! Pure planning and admission for the composed Molten world operator.
//!
//! The core orders typed component operations, reports the first stable
//! blocker, binds preview identity, and rechecks apply facts. It performs no
//! filesystem, process, network, clock, credential, storage, or component
//! operation.

#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world operator core composes closed typed protocol records"
    )
)]
#![cfg_attr(
    feature = "nightly-lints",
    allow(
        tigerstyle::path_segment_repetition,
        reason = "world operator protocol names remain explicit at the product boundary"
    )
)]

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod identity;
mod model;
mod planning;
mod receipt;

pub use identity::*;
pub use model::*;
pub use planning::*;
pub use receipt::*;

const BLAKE3_REFERENCE_PREFIX: &str = "blake3:";
const BLAKE3_HEX_DIGITS: usize = 64;

fn is_content_ref(value: &str) -> bool {
    let Some(digest) = value.strip_prefix(BLAKE3_REFERENCE_PREFIX) else {
        return false;
    };
    digest.len() == BLAKE3_HEX_DIGITS && digest.bytes().all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
}

#[cfg(test)]
mod tests;
