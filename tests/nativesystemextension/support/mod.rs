#[path = "cohort.rs"]
mod fixture;
mod ports;
mod templates;

pub use fixture::*;

mod ticks {
    pub const START_TICK: u64 = 10;
    pub const REQUEST_TICK: u64 = 20;
    pub const EFFECT_COMPLETION_TICK: u64 = 25;
    pub const CHECKPOINT_TICK: u64 = 30;
    pub const RESTART_TICK: u64 = 40;
    pub const DRAIN_TICK: u64 = 50;
    pub const STOP_TICK: u64 = 60;
}

mod bounds {
    use super::*;

    pub const STALE_GENERATION: u64 = GENERATION + 1;
    pub const SHORT_TIMEOUT_MS: u64 = 50;
    pub const NORMAL_TIMEOUT_MS: u64 = 5_000;
    pub const SMALL_OUTPUT_BYTES: u64 = 4;
    pub const FULL_OUTPUT_BYTES: u64 = 1_048_576;
    pub const MAX_VALUE_BYTES_USIZE: usize = 262_144;
    pub const OVERSIZED_VALUE_BYTES: usize = MAX_VALUE_BYTES_USIZE + 1;
    pub const EXPECTED_GENERIC_COMPLETIONS: usize = 1;
}

pub use self::bounds::*;
pub use self::ticks::*;
