pub(super) mod commands;
#[path = "ops/observe.rs"]
mod inspect;
mod shards;

type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

use self::inspect::*;
use self::shards::*;

#[cfg(test)]
mod tests;
