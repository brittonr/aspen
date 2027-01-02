//! Owned-state and supervision-suite records: builders, readers and their validation.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use super::codec::*;
use super::types::*;
use crate::denial::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

/// The canonical `<service-owned-state-v1 ...>` record for `input`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn owned_state_value(input: &OwnedStateInput) -> Result<PackedValue> {
    validate_owned_state_input(input)?;
    Ok(record("service-owned-state-v1", vec![
        string(SERVICE_OWNED_STATE_SCHEMA),
        string_field(molten_preserves_core::view::FieldLabel("service-id"), &input.service_id),
        record("manifest", vec![optional_ref_value(input.manifest_ref.as_deref())]),
        refs_field("owned-assertions", &input.owned_assertion_refs),
        refs_field("observers", &input.observer_refs),
        refs_field("live-refs", &input.live_ref_refs),
        refs_field("exposed-refs", &input.exposed_ref_refs),
        refs_field("pending-effects", &input.pending_effect_refs),
        refs_field("foreign-claims", &input.foreign_ref_claims),
        passing_checks(&["service-owned-state", "cleanup-index", "foreign-claims-explicit"]),
    ]))
}

/// Reads a `<service-owned-state-v1 ...>` record.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_owned_state(value: &PackedValue) -> Result<OwnedState> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-owned-state-v1",
        arity: 10,
        message: "expected <service-owned-state-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_OWNED_STATE_SCHEMA,
        field("service owned-state schema"),
        KernelError::Supervision,
    )?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "cleanup-index", field("service owned state"))?;
    let owned_state = OwnedState {
        state_ref: canonical_hash(value),
        service_id: record_string(&fields[1], "service-id")?,
        manifest_ref: record_optional_ref(&fields[2], "manifest")?,
        owned_assertion_refs: parse_ref_sequence(&fields[3], "owned-assertions")?,
        observer_refs: parse_ref_sequence(&fields[4], "observers")?,
        live_ref_refs: parse_ref_sequence(&fields[5], "live-refs")?,
        exposed_ref_refs: parse_ref_sequence(&fields[6], "exposed-refs")?,
        pending_effect_refs: parse_ref_sequence(&fields[7], "pending-effects")?,
        foreign_ref_claims: parse_ref_sequence(&fields[8], "foreign-claims")?,
        value: value.clone(),
    };
    validate_owned_state_parsed(&owned_state)?;
    debug_assert!(!owned_state.state_ref.is_empty());
    debug_assert!(!owned_state.service_id.is_empty());
    Ok(owned_state)
}

/// The canonical `<service-supervision-suite-v1 ...>` record for `input`.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn supervision_suite_value(input: &SupervisionSuiteInput) -> Result<PackedValue> {
    validate_suite_input(input)?;
    Ok(record("service-supervision-suite-v1", vec![
        string(SERVICE_SUPERVISION_SUITE_SCHEMA),
        record("manifest", vec![input.manifest.clone()]),
        values_field("links", &input.links),
        values_field("monitors", &input.monitors),
        record("restart-policy", vec![input.restart_policy.clone()]),
        record("owned-state", vec![input.owned_state.clone()]),
        u64_field("restart-attempt", input.restart_attempt),
        u64_field("logical-step", input.logical_step),
        evidence_value(&input.evidence),
        passing_checks(&[
            "canonical-service-supervision-suite",
            "logical-supervision-only",
            "bounded-restart-cleanup",
        ]),
    ]))
}

/// Reads a `<service-supervision-suite-v1 ...>` record and every record it binds.
// r[impl molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
pub fn parse_supervision_suite(value: &PackedValue) -> Result<SupervisionSuite> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-supervision-suite-v1",
        arity: 10,
        message: "expected <service-supervision-suite-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_SUPERVISION_SUITE_SCHEMA,
        field("service supervision suite schema"),
        KernelError::Supervision,
    )?;
    let checks = parse_checks(&fields[9])?;
    require_check(&checks, "logical-supervision-only", field("service supervision suite"))?;
    let manifest_value = record_value(&fields[1], "manifest")?;
    let restart_policy_value = record_value(&fields[4], "restart-policy")?;
    let owned_state_value = record_value(&fields[5], "owned-state")?;
    let suite = SupervisionSuite {
        suite_ref: canonical_hash(value),
        manifest: parse_unit_manifest(&manifest_value)?,
        links: parse_value_sequence(&fields[2], "links")?.iter().map(parse_unit_link).collect::<Result<_>>()?,
        monitors: parse_value_sequence(&fields[3], "monitors")?
            .iter()
            .map(parse_unit_monitor)
            .collect::<Result<_>>()?,
        restart_policy: parse_unit_restart_policy(&restart_policy_value)?,
        owned_state: parse_owned_state(&owned_state_value)?,
        restart_attempt: record_u64(&fields[6], "restart-attempt")?,
        logical_step: record_u64(&fields[7], "logical-step")?,
        evidence: parse_evidence(&fields[8])?,
        value: value.clone(),
    };
    validate_suite_parsed(&suite)?;
    debug_assert!(!suite.suite_ref.is_empty());
    debug_assert_eq!(suite.owned_state.service_id, suite.manifest.service_id);
    Ok(suite)
}

fn evidence_value(input: &SupervisionEvidenceInput) -> PackedValue {
    record("evidence", vec![
        refs_field("authority", &input.authority_refs),
        refs_field("resource", &input.resource_refs),
        refs_field("revocations", &input.revocation_refs),
        refs_field("retention", &input.retention_policy_refs),
        refs_field("prior-lifecycle", &input.prior_lifecycle_refs),
        refs_field("effect-log", &input.effect_log_refs),
    ])
}

fn parse_evidence(value: &PackedValue) -> Result<SupervisionEvidenceInput> {
    let fields = record_fields(value, ExpectedRecord {
        label: "evidence",
        arity: 6,
        message: "expected service supervision evidence",
    })?;
    Ok(SupervisionEvidenceInput {
        authority_refs: parse_ref_sequence(&fields[0], "authority")?,
        resource_refs: parse_ref_sequence(&fields[1], "resource")?,
        revocation_refs: parse_ref_sequence(&fields[2], "revocations")?,
        retention_policy_refs: parse_ref_sequence(&fields[3], "retention")?,
        prior_lifecycle_refs: parse_ref_sequence(&fields[4], "prior-lifecycle")?,
        effect_log_refs: parse_ref_sequence(&fields[5], "effect-log")?,
    })
}

fn validate_suite_input(input: &SupervisionSuiteInput) -> Result<()> {
    ensure_count_at_most(input.links.len(), "service supervision links")?;
    ensure_count_at_most(input.monitors.len(), "service supervision monitors")?;
    parse_unit_manifest(&input.manifest)?;
    parse_unit_restart_policy(&input.restart_policy)?;
    parse_owned_state(&input.owned_state)?;
    for link in &input.links {
        parse_unit_link(link)?;
    }
    for monitor in &input.monitors {
        parse_unit_monitor(monitor)?;
    }
    validate_evidence(&input.evidence)
}

fn validate_suite_parsed(suite: &SupervisionSuite) -> Result<()> {
    if suite.owned_state.service_id != suite.manifest.service_id {
        return Err(denied("owned state service id must match manifest service id"));
    }
    if suite.owned_state.manifest_ref.as_deref() != Some(suite.manifest.manifest_ref.as_str()) {
        return Err(denied("owned state manifest ref must match manifest"));
    }
    validate_evidence(&suite.evidence)
}

fn validate_owned_state_input(input: &OwnedStateInput) -> Result<()> {
    validate_unit_id(&input.service_id, molten_preserves_core::view::FieldLabel("service owned-state service id"))?;
    crate::wire::checked_optional_ref(input.manifest_ref.as_deref(), "service owned-state manifest ref", require_ref)?;
    validate_refs(&input.owned_assertion_refs, "service owned assertion ref")?;
    validate_refs(&input.observer_refs, "service observer ref")?;
    validate_refs(&input.live_ref_refs, "service live ref")?;
    validate_refs(&input.exposed_ref_refs, "service exposed ref")?;
    validate_refs(&input.pending_effect_refs, "service pending effect ref")?;
    validate_refs(&input.foreign_ref_claims, "service foreign claim ref")
}

fn validate_owned_state_parsed(owned_state: &OwnedState) -> Result<()> {
    validate_unit_id(
        &owned_state.service_id,
        molten_preserves_core::view::FieldLabel("service owned-state service id"),
    )?;
    crate::wire::checked_optional_ref(
        owned_state.manifest_ref.as_deref(),
        "service owned-state manifest ref",
        require_ref,
    )?;
    validate_refs(&owned_state.foreign_ref_claims, "service foreign claim ref")
}

fn validate_evidence(evidence: &SupervisionEvidenceInput) -> Result<()> {
    validate_refs(&evidence.authority_refs, "service supervision authority ref")?;
    validate_refs(&evidence.resource_refs, "service supervision resource ref")?;
    validate_refs(&evidence.revocation_refs, "service supervision revocation ref")?;
    validate_refs(&evidence.retention_policy_refs, "service supervision retention ref")?;
    validate_refs(&evidence.prior_lifecycle_refs, "service supervision lifecycle ref")?;
    validate_refs(&evidence.effect_log_refs, "service supervision effect log ref")
}

/// The identity of a `<service-failure-v1 ...>` marker, denying a malformed one.
pub(super) fn parse_failure_marker_ref(value: &PackedValue) -> Result<String> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-failure-v1",
        arity: 6,
        message: "expected <service-failure-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_FAILURE_MARKER_SCHEMA,
        field("service failure marker schema"),
        KernelError::Supervision,
    )?;
    require_check(&parse_checks(&fields[5])?, "logical-supervision", field("service failure marker"))?;
    Ok(canonical_hash(value))
}

pub(super) fn parse_monitor_notification_ref(value: &PackedValue) -> Result<String> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-monitor-notification-v1",
        arity: 7,
        message: "expected <service-monitor-notification-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_MONITOR_NOTIFICATION_SCHEMA,
        field("service monitor notification schema"),
        KernelError::Supervision,
    )?;
    require_check(&parse_checks(&fields[6])?, "failure-bound", field("service monitor notification"))?;
    Ok(canonical_hash(value))
}

pub(super) fn parse_retraction_ref(value: &PackedValue) -> Result<String> {
    let field = molten_preserves_core::view::FieldLabel;
    let fields = record_fields(value, ExpectedRecord {
        label: "service-retraction-v1",
        arity: 8,
        message: "expected <service-retraction-v1 ...>",
    })?;
    crate::wire::checked_schema(
        &fields[0],
        SERVICE_RETRACTION_SCHEMA,
        field("service retraction schema"),
        KernelError::Supervision,
    )?;
    require_check(&parse_checks(&fields[7])?, "service-owned-retraction", field("service retraction"))?;
    Ok(canonical_hash(value))
}
