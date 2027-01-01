#![allow(
    tigerstyle::path_segment_repetition,
    reason = "the world-authority CLI keeps operator DTO and denial-receipt ownership explicit"
)]

mod ops;
mod parse;

pub use self::ops::WorldAuthorityCommand;
pub use self::ops::run_world_authority_command;
use self::ops::*;
use self::parse::*;
