use super::super::*;

#[path = "parts/executor/admit.rs"]
mod admit;
#[path = "parts/executor/process.rs"]
mod process;
#[path = "parts/executor/types.rs"]
mod types;

use self::admit::callback_operation_ref;
pub use self::types::CallbackFailure;
pub use self::types::ExecutionTemplate;
pub use self::types::InvocationObservation;
pub use self::types::Process;
use self::types::*;
