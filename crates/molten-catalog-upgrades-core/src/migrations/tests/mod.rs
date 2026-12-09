//! Upgrade kernel tests. Parity refs were captured from the pre-extraction `molten` root at commit
//! 493563368 (`src/parity_capture/upgrades.rs`) and are rebuilt here from the same inputs.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod admission;
mod codec;
mod fixtures;
mod gating;
mod parity;
