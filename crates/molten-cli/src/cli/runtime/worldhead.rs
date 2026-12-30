#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-head CLI composes explicit operator records, capability namespaces, and fail-closed adapters"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "operator command names retain the public world-head protocol spelling"
    )
)]

use std::path::Path;

#[path = "worldhead/advance.rs"]
mod advance;
#[path = "worldhead/ops.rs"]
mod ops;

use self::advance::*;
pub(crate) use self::ops::WorldHeadCommand;
pub(crate) use self::ops::run_world_head_command;
use self::ops::*;
