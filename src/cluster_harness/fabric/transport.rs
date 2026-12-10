use std::io::Write;

use preserves::ValueImpl;

use crate::fabric_transport::*;

#[path = "transport/artifacts.rs"]
mod artifacts;
#[path = "transport/codec.rs"]
mod codec;
#[path = "transport/execution.rs"]
mod execution;
#[path = "transport/model.rs"]
mod model;
#[path = "transport/verify.rs"]
mod verify;

use self::artifacts::*;
use self::codec::*;
pub use self::execution::*;
pub use self::model::*;
use self::verify::*;
