#[path = "tests/effect.rs"]
mod dispatch;
mod fixtures;
#[path = "tests/direct.rs"]
mod wire;

use self::fixtures::*;
use super::*;
