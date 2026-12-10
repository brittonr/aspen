#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::non_trait_imports,
        tigerstyle::path_segment_repetition,
        reason = "the world-authority CLI keeps operator DTO and denial-receipt ownership explicit"
    )
)]

use std::path::Path;

mod ops;
mod parse;

pub(crate) use self::ops::WorldAuthorityCommand;
pub(crate) use self::ops::run_world_authority_command;
use self::ops::*;
use self::parse::*;
