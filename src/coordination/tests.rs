//! Coordination shell tests: the facade, the live clock, its transitions, and the ledger, catalog,
//! and MCP readers of coordination artifacts, over the kernel's packed values.

use molten_preserves_core::build::*;

use super::pacing::*;
use super::rebasing::*;

type Result<T, E = crate::error::Failure> = core::result::Result<T, E>;
type PackedValue = molten_preserves_core::model::PackedValue;
type CommitIntentValueInput<'a> = molten_coordination_core::apply::intent::CommitIntentValueInput<'a>;
type CoordinationRefSlices<'a> = molten_coordination_core::fixture::CoordinationRefSlices<'a>;
type FixtureRequestInput<'a> = molten_coordination_core::fixture::FixtureRequestInput<'a>;
type SharedClockReading = molten_coordination_core::time::SharedClockReading;

const TRANSITION_KIND_ADVANCE: &str = molten_coordination_core::receipt::TRANSITION_KIND_ADVANCE;
const TRANSITION_KIND_CONFLICTING_DUPLICATE: &str =
    molten_coordination_core::receipt::TRANSITION_KIND_CONFLICTING_DUPLICATE;
const TRANSITION_KIND_DENY_PRESERVE: &str = molten_coordination_core::receipt::TRANSITION_KIND_DENY_PRESERVE;
const TRANSITION_KIND_DUPLICATE_REPLAY: &str = molten_coordination_core::receipt::TRANSITION_KIND_DUPLICATE_REPLAY;
const TRANSITION_KIND_READ_OBSERVE: &str = molten_coordination_core::receipt::TRANSITION_KIND_READ_OBSERVE;

/// Test-only: replaces a runtime's clock without a committed basis transition, as fixtures move
/// time. It lives in this `#[cfg(test)]` module, so no library build compiles it: the shell
/// rebuilds the runtime on `clock` under its own seal and restores every committed field, so only
/// the clock changes.
pub(super) trait InstallClockForTest {
    fn install_clock_for_test(&mut self, clock: CoordinationClock);
}

impl InstallClockForTest for super::CoordinationRuntime {
    fn install_clock_for_test(&mut self, clock: CoordinationClock) {
        let admitted = CoordinationClockSeal::admitted();
        let rebuilt = Self::build(&self.manifest.value, &self.raft.manifest.value, clock, admitted).expect("rebuilt");
        let previous = std::mem::replace(self, rebuilt);
        self.manifest = previous.manifest;
        self.raft = previous.raft;
        self.state = previous.state;
        self.applied_operations = previous.applied_operations;
        self.receipts = previous.receipts;
        self.assertions = previous.assertions;
        self.tokens = previous.tokens;
        self.next_sequence = previous.next_sequence;
    }
}

fn fixture_ref(label: &str) -> String {
    molten_coordination_core::fixture::fixture_ref(label)
}

fn snapshot_from_state(state: &CoordinationState) -> Result<CoordinationStateSnapshot> {
    molten_coordination_core::snapshot::snapshot_from_state(state).map_err(crate::error::Failure::from_kernel)
}

fn coordination_namespace(service: &str) -> String {
    molten_coordination_core::status::coordination_namespace(service)
}

fn coordination_commit_intent_value(input: CommitIntentValueInput<'_>) -> Result<PackedValue> {
    molten_coordination_core::apply::intent::coordination_commit_intent_value(input)
        .map_err(crate::error::Failure::from_kernel)
}

fn bind_token_claim(
    state: &mut CoordinationState,
    claim: &CoordinationTokenClaim,
    commit_receipt_ref: &str,
) -> Result<FencingToken> {
    molten_coordination_core::tokens::bind_token_claim(state, claim, commit_receipt_ref)
        .map_err(crate::error::Failure::from_kernel)
}

const COORDINATION_RECEIPT_FIELD_COUNT: u64 = 13;

fn fixture_request(input: FixtureRequestInput<'_>) -> Result<PackedValue> {
    molten_coordination_core::fixture::fixture_request(input).map_err(crate::error::Failure::from_kernel)
}

fn canonical_hash(value: &PackedValue) -> Result<String> {
    Ok(molten_preserves_core::build::canonical_hash(value))
}

fn to_text(value: &PackedValue) -> Result<String> {
    crate::preserves_rail::to_text(&crate::preserves_rail::iovalue_from_packed(value)?)
}

fn artifact_kind(value: &PackedValue) -> &'static str {
    crate::ledger::artifact_kind(&crate::preserves_rail::iovalue_from_packed(value).expect("artifact value"))
}

fn len_u64(count: usize) -> Result<u64> {
    u64::try_from(count).map_err(|_| crate::error::Failure::invalid_harness("coordination length overflow"))
}

fn simple_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    molten_coordination_core::values::simple_record(value, label, arity).map_err(crate::error::Failure::from_kernel)
}

fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    molten_coordination_core::values::parse_checks(value).map_err(crate::error::Failure::from_kernel)
}

fn lease_expiry(payload: Option<&PackedValue>, now: u64) -> Result<u64> {
    let ttl = payload.map(|value| simple_record(value, "lease", 1).map(|fields| fields[0].clone())).transpose()?;
    let ttl = ttl
        .map(|value| molten_coordination_core::values::required_u64(&value, "coordination lease ttl"))
        .transpose()
        .map_err(crate::error::Failure::from_kernel)?;
    molten_coordination_core::time::lease_expiry(ttl, now).map_err(crate::error::Failure::from_kernel)
}

/// The message the coordination shell rendered before extraction, through the root ref check.
fn root_ref_failure(value: &str, label: &str) -> crate::error::Failure {
    let error = crate::preserves_rail::validate_content_ref(value).expect_err("malformed ref");
    crate::error::Failure::invalid_harness(format!("{label} must be a canonical blake3 content ref: {error}"))
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn kernel_ref_refusals_convert_to_the_root_ref_failure_text() {
    let label = "coordination test ref";
    let digest = "a".repeat(64);
    for value in [
        "sha256:00".to_string(),
        "blake3:00".to_string(),
        format!("blake3:{}", digest.to_uppercase()),
    ] {
        let error = molten_coordination_core::refs::validate_ref(&value, label).expect_err("malformed ref");
        assert_eq!(super::facade::coordination_failure(error), root_ref_failure(&value, label), "{value}");
    }
    assert_eq!(molten_coordination_core::refs::validate_ref(&format!("blake3:{digest}"), label), Ok(()));
}

#[test]
fn other_kernel_refusals_keep_their_text_as_invalid_harness_failures() {
    let error = molten_coordination_core::refs::validate_ref("", "coordination test ref").expect_err("empty ref");
    let expected = crate::error::Failure::invalid_harness("coordination test ref must not be empty");
    assert_eq!(super::facade::coordination_failure(error), expected);
    let overflow =
        molten_coordination_core::error::CoordinationError::Denied("coordination lease expiry overflows clock ticks");
    let denied = super::facade::coordination_failure(overflow);
    assert_eq!(denied, crate::error::Failure::invalid_harness("coordination lease expiry overflows clock ticks"));
    assert_eq!(denied.class(), None);
}

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p003/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p004/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p005/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p006/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/tests/m000/p007/body.rs"));
