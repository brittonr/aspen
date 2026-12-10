use molten_core::world_commit::SnapshotProfileRef;
use molten_core::world_commit::WorldCommitRef;
use molten_core::world_promotion::*;

use super::super::*;
use super::grants::*;
use super::support::*;
use crate::deterministic_replay::ConsumedEffect;
use crate::deterministic_replay::EffectLogEntry;
use crate::deterministic_replay::EffectLogValidationInput;
use crate::deterministic_replay::validate_effect_log;
use crate::world_head::WorldHeadStatePort;

mod atomic;
mod authority;
mod dispatch;
mod fakes;
mod grants;
mod identity;
mod persistence;

use self::authority::promoted_with_uncertain_attempt;
use self::fakes::FailingDispatcher;
use self::fakes::FailingStore;
use self::grants::force_head;
use self::grants::promote;
use self::grants::remove_row;
use self::identity::expected_initial_attempt;
use self::identity::promotion_request_for_branch;
