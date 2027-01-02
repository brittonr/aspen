#[path = "lifecycle/evidence.rs"]
mod evidence;
#[path = "lifecycle/run.rs"]
pub(crate) mod exec;
#[path = "lifecycle/status.rs"]
pub(crate) mod health;
#[path = "lifecycle/hosting.rs"]
mod hosting;
#[path = "lifecycle/live.rs"]
mod live;
#[path = "lifecycle/mantle.rs"]
pub(crate) mod rootkey;
#[path = "lifecycle/stdio.rs"]
mod stdio;

use self::evidence::*;
pub use self::rootkey::MantleTrustVerifyMode;
pub use self::rootkey::verify_mantle_trust_file_with_roots;
