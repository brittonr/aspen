use super::model;
use super::profile;

mod analysis;
mod build;

use self::analysis::compare_phase;
use self::analysis::compatibility_blockers;
use self::analysis::validate_normalized_phases;
pub use self::build::BenchmarkRunInput;
pub use self::build::benchmark_ref;
pub use self::build::benchmark_run_ref;
pub use self::build::build_benchmark_run;
pub use self::build::compare_benchmark_runs;
pub use self::build::validate_benchmark_run;
pub use self::build::validate_suite_instance;

const MIN_STATISTICAL_SAMPLES: usize = 2;
const NORMAL_95_MULTIPLIER_MILLI: u128 = 1_960;
const MILLI_SCALE: u128 = 1_000;
const BINARY_SEARCH_HALVING_SHIFT: u32 = 1;
