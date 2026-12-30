mod measurements;
mod process;

pub use self::measurements::parse_sightglass_measurements;
pub use self::process::SightglassProcessInvocation;
pub use self::process::SightglassProcessResult;
pub use self::process::run_sightglass_process;
pub use self::process::sightglass_arguments;

const BOUNDED_READ_BUFFER_BYTES: usize = 8_192;
const ADJACENT_PAIR_WIDTH: usize = 2;
