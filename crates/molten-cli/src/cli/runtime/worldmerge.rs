#![allow(
    tigerstyle::path_segment_repetition,
    reason = "operator commands retain the public world-merge protocol spelling"
)]

#[path = "worldmerge/helpers.rs"]
mod helpers;
#[path = "worldmerge/ops.rs"]
mod ops;

use self::helpers::*;
pub use self::ops::WorldMergeCommand;
pub use self::ops::run_world_merge_command;
use self::ops::*;
