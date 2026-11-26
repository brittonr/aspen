//! The coordination facade: the pre-extraction public functions over `molten-coordination-core`,
//! keeping their names and `crate::error::Result`. Kernel refusals convert with
//! `Failure::from_kernel`; clock-port failures keep their own `Failure` and class.

/// A kernel refusal as the `Failure` the pre-extraction shell produced.
pub(super) fn coordination_failure(error: molten_coordination_core::error::CoordinationError) -> crate::error::Failure {
    crate::error::Failure::from_kernel(error)
}

/// A runtime step's failure: the clock port's own `Failure`, or a converted kernel refusal.
pub(super) fn runtime_failure(
    error: molten_coordination_core::runtime::RuntimeError<crate::error::Failure>,
) -> crate::error::Failure {
    match error {
        molten_coordination_core::runtime::RuntimeError::Clock(failure) => failure,
        molten_coordination_core::runtime::RuntimeError::Coordination(error) => coordination_failure(error),
    }
}

/// The kernel's canonical ref check for the shell's test-only clock constructors.
#[cfg(any(test, feature = "test-fixtures"))]
pub(super) fn validate_coordination_ref(value: &str, label: &str) -> crate::error::Result<()> {
    molten_coordination_core::refs::validate_ref(value, label).map_err(coordination_failure)
}

pub fn coordination_service_manifest_value(
    input: &molten_coordination_core::manifest::CoordinationServiceManifestInput,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::manifest::coordination_service_manifest_value(input).map_err(coordination_failure)
}

pub fn parse_coordination_service_manifest(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::manifest::CoordinationServiceManifest> {
    molten_coordination_core::manifest::parse_coordination_service_manifest(value).map_err(coordination_failure)
}

pub fn coordination_request_value(
    input: &molten_coordination_core::request::CoordinationRequestInput,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::request::coordination_request_value(input).map_err(coordination_failure)
}

pub fn parse_coordination_request(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::request::CoordinationRequest> {
    molten_coordination_core::request::parse_coordination_request(value).map_err(coordination_failure)
}

pub fn fencing_token_value(
    key: &str,
    owner: &str,
    token: u64,
    lease_epoch: u64,
    commit_receipt_ref: &str,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::tokens::fencing_token_value(key, owner, token, lease_epoch, commit_receipt_ref)
        .map_err(coordination_failure)
}

pub fn parse_fencing_token(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::tokens::FencingToken> {
    molten_coordination_core::tokens::parse_fencing_token(value).map_err(coordination_failure)
}

pub fn coordination_state_snapshot_value(
    state: &molten_coordination_core::state::CoordinationState,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::snapshot::coordination_state_snapshot_value(state).map_err(coordination_failure)
}

pub fn parse_coordination_state_snapshot(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::snapshot::CoordinationStateSnapshot> {
    molten_coordination_core::snapshot::parse_coordination_state_snapshot(value).map_err(coordination_failure)
}

pub fn coordination_status_assertion_value(
    input: molten_coordination_core::assertion::StatusAssertionInput<'_>,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::assertion::coordination_status_assertion_value(input).map_err(coordination_failure)
}

pub fn parse_coordination_status_assertion(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::assertion::CoordinationStatusAssertion> {
    molten_coordination_core::assertion::parse_coordination_status_assertion(value).map_err(coordination_failure)
}

pub fn coordination_receipt_value(
    input: molten_coordination_core::receipt::ReceiptValueInput<'_>,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::receipt::coordination_receipt_value(input).map_err(coordination_failure)
}

pub fn parse_coordination_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::receipt::CoordinationReceipt> {
    molten_coordination_core::receipt::parse_coordination_receipt(value).map_err(coordination_failure)
}

pub fn coordination_apply_report_value(
    input: molten_coordination_core::report::ApplyReportValueInput<'_>,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::report::coordination_apply_report_value(input).map_err(coordination_failure)
}

pub fn parse_coordination_apply_report(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::report::CoordinationApplyReport> {
    molten_coordination_core::report::parse_coordination_apply_report(value).map_err(coordination_failure)
}

// r[impl molten.coordination.batched_control_plane_operations]
pub fn coordination_batch_envelope_value(
    input: &molten_coordination_core::batch::CoordinationBatchEnvelopeInput,
) -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::batch::coordination_batch_envelope_value(input).map_err(coordination_failure)
}

pub fn parse_coordination_batch_envelope(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::batch::CoordinationBatchEnvelope> {
    molten_coordination_core::batch::parse_coordination_batch_envelope(value).map_err(coordination_failure)
}

pub fn coordination_supported_services() -> Vec<String> {
    molten_coordination_core::manifest::supported_services()
}

pub fn coordination_summary(value: &molten_preserves_core::model::PackedValue) -> crate::error::Result<String> {
    molten_coordination_core::summary::coordination_summary(value).map_err(coordination_failure)
}

pub fn coordination_fixture_manifest_value() -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::fixture::coordination_fixture_manifest_value().map_err(coordination_failure)
}

// r[impl molten.coordination.engine_switchover_gates]
pub fn coordination_engine_epoch_admission(
    input: &molten_coordination_core::registry::ConsensusEngineEpochGateInput,
) -> crate::error::Result<molten_coordination_core::registry::ConsensusEngineEpochGateReceipt> {
    molten_coordination_core::registry::consensus_engine_epoch_gate(input).map_err(crate::error::Failure::from_kernel)
}

/// Applies one canonical coordination request; see `molten_coordination_core::apply`.
pub fn apply_coordination_request(
    runtime: &mut super::CoordinationRuntime,
    request_value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::runtime::CoordinationApplyResult> {
    molten_coordination_core::apply::apply_coordination_request(
        runtime,
        request_value,
        &crate::raft_control_plane::TextCommandScreen,
    )
    .map_err(runtime_failure)
}

// r[impl molten.coordination.batched_control_plane_operations]
pub fn apply_coordination_batch(
    runtime: &mut super::CoordinationRuntime,
    envelope_value: &molten_preserves_core::model::PackedValue,
) -> crate::error::Result<molten_coordination_core::batch::CoordinationBatchApplyResult> {
    molten_coordination_core::batch::apply_coordination_batch(
        runtime,
        envelope_value,
        &crate::raft_control_plane::TextCommandScreen,
    )
    .map_err(runtime_failure)
}

/// Builds a live coordination runtime on the built-in single-process control-registry group,
/// sampling time from `clock`, which must be a sealed live clock from [`CoordinationClock::live`].
///
/// The manifest's `control_group_ref` must name that group's manifest; any other group fails closed
/// instead of being silently replaced. Use [`new_coordination_runtime_with_control_group`] to bind
/// an explicit control-registry group manifest.
pub fn new_coordination_runtime(
    manifest_value: &molten_preserves_core::model::PackedValue,
    clock: super::pacing::CoordinationClock,
) -> crate::error::Result<super::CoordinationRuntime> {
    let control_group_value = control_registry_fixture_manifest()?;
    new_coordination_runtime_with_control_group(manifest_value, &control_group_value, clock)
}

// r[impl molten.coordination.truthful_tokens_assertions_and_expiry]
/// Builds a live coordination runtime whose in-process control registry runs the supplied group
/// manifest. The coordination manifest's `control_group_ref` must equal that manifest's canonical
/// ref. `clock` must be a sealed live clock whose basis matches its provenance, whatever crate
/// features are enabled; deterministic clocks are accepted only by
/// [`new_coordination_simulation_runtime`].
pub fn new_coordination_runtime_with_control_group(
    manifest_value: &molten_preserves_core::model::PackedValue,
    control_group_manifest_value: &molten_preserves_core::model::PackedValue,
    clock: super::pacing::CoordinationClock,
) -> crate::error::Result<super::CoordinationRuntime> {
    clock.verify_live_provenance()?;
    let admitted = super::pacing::CoordinationClockSeal::admitted();
    super::CoordinationRuntime::build(manifest_value, control_group_manifest_value, clock, admitted)
        .map_err(coordination_failure)
}

/// Builds a deterministic simulation runtime on the built-in control-registry group. It accepts
/// only a deterministic clock (outside tests, `run-fixture` uses one frozen at tick zero, so its
/// leases never expire), and its clock is never replaced by a live clock transition. It serves
/// simulations, not live coordination.
pub fn new_coordination_simulation_runtime(
    manifest_value: &molten_preserves_core::model::PackedValue,
    clock: super::pacing::CoordinationClock,
) -> crate::error::Result<super::CoordinationRuntime> {
    if clock.is_live() {
        return Err(crate::error::Failure::invalid_harness(
            "coordination simulation runtimes take a deterministic clock; live clocks use new_coordination_runtime",
        ));
    }
    let control_group_value = control_registry_fixture_manifest()?;
    let admitted = super::pacing::CoordinationClockSeal::admitted();
    super::CoordinationRuntime::build(manifest_value, &control_group_value, clock, admitted)
        .map_err(coordination_failure)
}

/// Runs the deterministic coordination fixture on a simulation runtime frozen at tick zero.
pub fn run_coordination_fixture() -> crate::error::Result<molten_coordination_core::runtime::CoordinationFixtureRun> {
    let manifest_value = coordination_fixture_manifest_value()?;
    let mut runtime =
        new_coordination_simulation_runtime(&manifest_value, super::pacing::CoordinationClock::simulation_fixture())?;
    molten_coordination_core::fixture::run_coordination_fixture(
        &mut runtime,
        &manifest_value,
        &crate::raft_control_plane::TextCommandScreen,
    )
    .map_err(runtime_failure)
}

fn control_registry_fixture_manifest() -> crate::error::Result<molten_preserves_core::model::PackedValue> {
    molten_coordination_core::registry::control_registry_fixture_manifest_value()
        .map_err(crate::error::Failure::from_kernel)
}
