#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod capsule;
mod evidence;
mod limits;
mod plan;
mod schemas;
mod trace;

pub use capsule::*;
pub use evidence::*;
pub use limits::*;
pub use plan::*;
pub use schemas::*;
pub use trace::*;

pub const WORLD_REPLAY_OPERATIONS_PER_STEP: usize = 3;
pub const WORLD_REPLAY_FIXED_OPERATIONS: usize = 4;

pub const WORLD_REPLAY_NON_CLAIMS: &[&str] = &[
    "replay does not prove universal determinism",
    "logical and opaque profiles are not semantically equivalent",
    "capsule possession does not transfer capability or authority",
    "replay does not prove external effect completion",
    "import does not move a branch or activate a runtime",
    "replay and import receipts do not grant release eligibility",
];
