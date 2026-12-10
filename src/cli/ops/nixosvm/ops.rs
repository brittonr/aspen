#[path = "ops/commands.rs"]
mod commands;
#[path = "ops/observe.rs"]
mod observe;
#[path = "ops/shards.rs"]
mod shards;

use self::commands::FilePath;
use self::commands::Outcome;
pub(super) use self::commands::run;
use self::observe::*;
use self::shards::*;
use super::NixosVmCommand;
use super::command;
use super::io;

#[cfg(test)]
#[path = "ops/tests.rs"]
mod tests;
