pub(super) mod commands;
mod observe;
mod shards;

type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

use self::observe::*;
use self::shards::*;

#[cfg(test)]
mod tests;
