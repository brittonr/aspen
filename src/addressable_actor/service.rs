use molten_core::addressable_actor::*;

use super::*;

mod apply;
mod reconcile;

pub use self::apply::*;
use self::reconcile::*;

const MAX_ACTOR_STATUS_EVENTS: usize = 64;
const UNKNOWN_EFFECT_OPERATION_PREFIX: &str = "unknown-effect:";
