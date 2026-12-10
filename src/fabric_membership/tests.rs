#[path = "tests/recovery/quarantine.rs"]
mod clearance;
#[path = "tests/recovery/legacy.rs"]
mod compat;
#[path = "tests/core/lifecycle.rs"]
mod doubles;
#[path = "tests/recovery/fencing.rs"]
mod fencing;
#[path = "tests/core/fixtures.rs"]
mod fixtures;
#[path = "tests/core/persistence.rs"]
mod persistence;
#[path = "tests/recovery/recovery.rs"]
mod recovery;
#[path = "tests/core/shell.rs"]
mod smoke;

use std::hash::Hasher;

use self::doubles::*;
use self::fixtures::*;
use self::persistence::*;
use self::recovery::*;
use super::*;
