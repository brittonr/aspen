use molten_core::addressable_actor::*;

use super::*;

#[path = "service/reconcile.rs"]
mod converge;
#[path = "service/apply.rs"]
mod enact;

use self::converge::*;
pub use self::enact::*;

const MAX_ACTOR_STATUS_EVENTS: usize = 64;
const UNKNOWN_EFFECT_OPERATION_PREFIX: &str = "unknown-effect:";
