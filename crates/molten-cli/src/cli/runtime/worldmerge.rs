#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        reason = "the world-merge CLI composes explicit commits, root maps, profiles, and bounded operator output"
    )
)]
#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::path_segment_repetition,
        reason = "operator commands retain the public world-merge protocol spelling"
    )
)]

use std::collections::BTreeMap;

#[path = "worldmerge/helpers.rs"]
mod helpers;
#[path = "worldmerge/ops.rs"]
mod ops;

use self::helpers::*;
pub(crate) use self::ops::WorldMergeCommand;
pub(crate) use self::ops::run_world_merge_command;
use self::ops::*;
