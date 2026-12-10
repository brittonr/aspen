use super::comparison;
use super::model;
use super::profile;

mod measurements;
mod process;

use self::measurements::AdmittedProcessFile;
use self::measurements::open_admitted_process_file;
pub use self::measurements::parse_sightglass_measurements;
use self::measurements::read_bounded;
pub use self::process::SightglassProcessInvocation;
pub use self::process::SightglassProcessResult;
pub use self::process::run_sightglass_process;
pub use self::process::sightglass_arguments;

const BOUNDED_READ_BUFFER_BYTES: usize = 8_192;
const ADJACENT_PAIR_WIDTH: usize = 2;
