mod admission;
mod fixtures;
mod helpers;
#[path = "tests/direct.rs"]
mod lan;
mod loopback;
#[path = "parts/tests/p005/body.rs"]
mod net;

use preserves::ValueImpl;

use self::admission::*;
pub(crate) use self::fixtures::*;
pub(crate) use self::helpers::*;
use self::loopback::*;
pub(crate) use self::net::*;
use super::*;
use crate::fabric_transport::*;
