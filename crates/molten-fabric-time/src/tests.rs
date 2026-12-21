#[path = "tests/capacity.rs"]
mod alloc;
mod deadlines;
mod durable_schedule;
mod entropyevidence;
mod fixtures;
mod properties;
mod replay;
mod scheduler;
#[path = "tests/adapters/mod.rs"]
mod scheduler_adapters;

use self::alloc::*;
use self::fixtures::*;
use super::*;
