#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod lease;
mod ledger;
mod model;
mod protocol;
mod protocolrules;

pub use lease::*;
use ledger::*;
pub use model::*;
pub use protocol::*;
pub use protocolrules::*;

use super::*;

const INITIAL_STATE_VERSION: u64 = 0;
const VERSION_INCREMENT: u64 = 1;
const INITIAL_LOG_OFFSET: u64 = 0;
const LOG_OFFSET_INCREMENT: u64 = 1;
const INITIAL_LEASE_EPOCH: u64 = 0;
const LEASE_EPOCH_INCREMENT: u64 = 1;

pub fn initial_reference_state(kind: crate::fabric::ReferenceSystemKind) -> ReferenceServiceState {
    match kind {
        crate::fabric::ReferenceSystemKind::TransactionalKeyValue => {
            ReferenceServiceState::TransactionalKeyValue(TransactionalKeyValueState::default())
        }
        crate::fabric::ReferenceSystemKind::ReplicatedLog => {
            ReferenceServiceState::ReplicatedLog(ReplicatedLogState::default())
        }
        crate::fabric::ReferenceSystemKind::DistributedScheduler => {
            ReferenceServiceState::DistributedScheduler(DistributedSchedulerState::default())
        }
    }
}

pub fn apply_reference_operation(
    state: &ReferenceServiceState,
    operation: &ReferenceServiceOperation,
) -> Result<ReferenceServiceTransition, ReferenceServiceIssue> {
    if state.kind() != operation.kind() {
        return Err(ReferenceServiceIssue::ServiceKindMismatch {
            state: state.kind(),
            operation: operation.kind(),
        });
    }
    debug_assert_eq!(state.kind(), operation.kind());
    let result = match (state, operation) {
        (
            ReferenceServiceState::TransactionalKeyValue(state),
            ReferenceServiceOperation::TransactionalKeyValue(operation),
        ) => apply_transaction(state, operation),
        (ReferenceServiceState::ReplicatedLog(state), ReferenceServiceOperation::ReplicatedLog(operation)) => {
            apply_log(state, operation)
        }
        (
            ReferenceServiceState::DistributedScheduler(state),
            ReferenceServiceOperation::DistributedScheduler(operation),
        ) => apply_scheduler(state, operation),
        _ => Err(ReferenceServiceIssue::ServiceKindMismatch {
            state: state.kind(),
            operation: operation.kind(),
        }),
    };
    debug_assert!(result.as_ref().is_ok_and(|t| t.next.kind() == state.kind()) || result.is_err());
    result
}

fn reference_transition(
    next: ReferenceServiceState,
    decision: ReferenceTransitionDecision,
    required_ports: Vec<crate::fabric::FabricPortClass>,
    semantic_invariants: Vec<&'static str>,
) -> ReferenceServiceTransition {
    ReferenceServiceTransition {
        next,
        decision,
        required_ports,
        semantic_invariants,
    }
}

fn validate_reference(field: crate::shared::FieldTag, value: &str) -> Result<(), ReferenceServiceIssue> {
    if super::valid_ref(value) {
        Ok(())
    } else {
        Err(ReferenceServiceIssue::MalformedRef {
            field: field.0,
            value: value.to_string(),
        })
    }
}

fn validate_identifier(field: crate::shared::FieldTag, value: &str) -> Result<(), ReferenceServiceIssue> {
    let is_valid = !value.is_empty()
        && value.len() <= super::MAX_WORLD_IDENTIFIER_BYTES
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | ':' | '-' | '_'));
    if is_valid {
        Ok(())
    } else {
        Err(ReferenceServiceIssue::MalformedIdentifier {
            field: field.0,
            value: value.to_string(),
        })
    }
}

pub const fn initial_transaction_version() -> u64 {
    INITIAL_STATE_VERSION
}
