#[path = "runner/process.rs"]
mod child;
#[path = "runner/measurements.rs"]
mod metrics;

pub use self::child::SightglassProcessInvocation;
pub use self::child::SightglassProcessResult;
pub use self::child::run_sightglass_process;
pub use self::child::sightglass_arguments;
pub use self::metrics::parse_sightglass_measurements;

const BOUNDED_READ_BUFFER_BYTES: usize = 8_192;
const ADJACENT_PAIR_WIDTH: usize = 2;
