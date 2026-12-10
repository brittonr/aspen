//! Coordination shell tests: the facade, the live clock, its transitions, and the ledger, catalog,
//! and MCP readers of coordination artifacts, over the kernel's packed values.

use molten_preserves_core::build::*;

use super::pacing::*;
use super::rebasing::*;
use super::*;

type TestCase = hegel::TestCase;

type Result<T, E = crate::failures::Failure> = core::result::Result<T, E>;
type PackedValue = molten_preserves_core::model::PackedValue;
type CommitIntentValueInput<'a> = molten_coordination_core::pipeline::proposal::CommitIntentValueInput<'a>;
type CoordinationRefSlices<'a> = molten_coordination_core::scripted::CoordinationRefSlices<'a>;
type FixtureRequestInput<'a> = molten_coordination_core::scripted::FixtureRequestInput<'a>;
type SharedClockReading = molten_coordination_core::chronology::SharedClockReading;

const TRANSITION_KIND_ADVANCE: &str = molten_coordination_core::voucher::TRANSITION_KIND_ADVANCE;
const TRANSITION_KIND_CONFLICTING_DUPLICATE: &str =
    molten_coordination_core::voucher::TRANSITION_KIND_CONFLICTING_DUPLICATE;
const TRANSITION_KIND_DENY_PRESERVE: &str = molten_coordination_core::voucher::TRANSITION_KIND_DENY_PRESERVE;
const TRANSITION_KIND_DUPLICATE_REPLAY: &str = molten_coordination_core::voucher::TRANSITION_KIND_DUPLICATE_REPLAY;
const TRANSITION_KIND_READ_OBSERVE: &str = molten_coordination_core::voucher::TRANSITION_KIND_READ_OBSERVE;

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
    molten_coordination_core::scripted::fixture_ref(label)
}

fn snapshot_from_state(state: &CoordinationState) -> Result<CoordinationStateSnapshot> {
    molten_coordination_core::capture::snapshot_from_state(state).map_err(crate::failures::Failure::from_kernel)
}

fn coordination_namespace(service: &str) -> String {
    molten_coordination_core::gatekeeping::coordination_namespace(service)
}

fn coordination_commit_intent_value(input: CommitIntentValueInput<'_>) -> Result<PackedValue> {
    molten_coordination_core::pipeline::proposal::coordination_commit_intent_value(input)
        .map_err(crate::failures::Failure::from_kernel)
}

fn bind_token_claim(
    state: &mut CoordinationState,
    claim: &CoordinationTokenClaim,
    commit_receipt_ref: &str,
) -> Result<FencingToken> {
    molten_coordination_core::tokens::bind_token_claim(state, claim, commit_receipt_ref)
        .map_err(crate::failures::Failure::from_kernel)
}

const COORDINATION_RECEIPT_FIELD_COUNT: u64 = 13;

fn fixture_request(input: FixtureRequestInput<'_>) -> Result<PackedValue> {
    molten_coordination_core::scripted::fixture_request(input).map_err(crate::failures::Failure::from_kernel)
}

fn canonical_hash(value: &PackedValue) -> Result<String> {
    Ok(molten_preserves_core::build::canonical_hash(value))
}

fn to_text(value: &PackedValue) -> Result<String> {
    crate::codec::to_text(&crate::codec::iovalue_from_packed(value)?)
}

fn artifact_kind(value: &PackedValue) -> &'static str {
    crate::journal::artifact_kind(&crate::codec::iovalue_from_packed(value).expect("artifact value"))
}

fn len_u64(count: usize) -> Result<u64> {
    u64::try_from(count).map_err(|_| crate::failures::Failure::invalid_harness("coordination length overflow"))
}

fn simple_record<'a>(value: &'a PackedValue, label: &str, arity: u64) -> Result<&'a [PackedValue]> {
    molten_coordination_core::values::simple_record(value, label, arity).map_err(crate::failures::Failure::from_kernel)
}

fn parse_checks(value: &PackedValue) -> Result<Vec<(String, String)>> {
    molten_coordination_core::values::parse_checks(value).map_err(crate::failures::Failure::from_kernel)
}

fn lease(ttl: u64) -> PackedValue {
    record("lease", vec![u64_value(ttl)])
}

fn presented_time(ticks: u64) -> PackedValue {
    record("now", vec![u64_value(ticks)])
}

fn lease_expiry(payload: Option<&PackedValue>, now: u64) -> Result<u64> {
    let ttl = payload.map(|value| simple_record(value, "lease", 1).map(|fields| fields[0].clone())).transpose()?;
    let ttl = ttl
        .map(|value| molten_coordination_core::values::required_u64(&value, "coordination lease ttl"))
        .transpose()
        .map_err(crate::failures::Failure::from_kernel)?;
    molten_coordination_core::chronology::lease_expiry(ttl, now).map_err(crate::failures::Failure::from_kernel)
}

/// The message the coordination shell rendered before extraction, through the root ref check.
fn root_ref_failure(value: &str, label: &str) -> crate::failures::Failure {
    let error = crate::codec::validate_content_ref(value).expect_err("malformed ref");
    crate::failures::Failure::invalid_harness(format!("{label} must be a canonical blake3 content ref: {error}"))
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
        let error = molten_coordination_core::refcheck::validate_ref(&value, label).expect_err("malformed ref");
        assert_eq!(super::facade::coordination_failure(error), root_ref_failure(&value, label), "{value}");
    }
    assert_eq!(molten_coordination_core::refcheck::validate_ref(&format!("blake3:{digest}"), label), Ok(()));
}

#[test]
fn other_kernel_refusals_keep_their_text_as_invalid_harness_failures() {
    let error = molten_coordination_core::refcheck::validate_ref("", "coordination test ref").expect_err("empty ref");
    let expected = crate::failures::Failure::invalid_harness("coordination test ref must not be empty");
    assert_eq!(super::facade::coordination_failure(error), expected);
    let overflow =
        molten_coordination_core::denial::CoordinationError::Denied("coordination lease expiry overflows clock ticks");
    let denied = super::facade::coordination_failure(overflow);
    assert_eq!(denied, crate::failures::Failure::invalid_harness("coordination lease expiry overflows clock ticks"));
    assert_eq!(denied.class(), None);
}

#[path = "tests/primitives/core.rs"]
mod basics;
#[path = "tests/clock/fencing.rs"]
mod fencing;
#[path = "tests/clock/live.rs"]
mod live;
#[path = "tests/primitives/modes_and_batches.rs"]
mod modes_and_batches;
#[path = "tests/primitives/properties.rs"]
mod properties;
#[path = "tests/clock/replay.rs"]
mod replay;
#[path = "tests/primitives/trace.rs"]
mod trace;
#[path = "tests/clock/transitions.rs"]
mod transitions;

use self::basics::*;
use self::fencing::*;
use self::properties::*;
