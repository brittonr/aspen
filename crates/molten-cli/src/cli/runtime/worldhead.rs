#![allow(
    tigerstyle::path_segment_repetition,
    reason = "operator command names retain the public world-head protocol spelling"
)]

#[path = "worldhead/advance.rs"]
mod advance;
#[path = "worldhead/ops.rs"]
mod ops;

use self::advance::*;
pub use self::ops::WorldHeadCommand;
pub use self::ops::run_world_head_command;
use self::ops::*;
