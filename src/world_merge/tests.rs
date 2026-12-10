use std::collections::BTreeMap;

use molten_core::world_commit::RootKind;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_commit::WorldRootRef;
use molten_core::world_merge::*;

use super::*;

mod core;
mod failures;
mod migrations;
mod publication;
