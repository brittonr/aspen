#[path = "lifecycle/evidence.rs"]
mod evidence;
#[path = "lifecycle/hosting.rs"]
mod hosting;
#[path = "lifecycle/run.rs"]
mod run;
#[path = "lifecycle/status.rs"]
mod status;
#[path = "lifecycle/stdio.rs"]
mod stdio;

use self::evidence::*;
pub(crate) use self::run::init;
pub(crate) use self::run::run;
pub(crate) use self::run::run_loop;
pub(crate) use self::run::serve;
pub(crate) use self::status::control_history;
use self::status::serve_live;
pub(crate) use self::status::show;
pub(crate) use self::status::status;
pub(crate) use self::status::stop;
use super::command;
use super::core;
