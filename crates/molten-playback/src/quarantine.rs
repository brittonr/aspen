//! Quarantine replay capsule ingestion and `first_divergence` inspection.
//!
//! Directly inspects canonical `aspen.actor-quarantine-replay-capsule.v1` records emitted by
//! `ClusterActorRouter` using [`crate::divergence::first_divergence_between_parts`].

use super::*;
pub use crate::wal_quarantine::WAL_QUARANTINE_RECORD_LABEL;
pub use crate::wal_quarantine::WAL_QUARANTINE_SCHEMA_V1;
pub use crate::wal_quarantine::WalQuarantineInput;
pub use crate::wal_quarantine::WalQuarantineReason;
pub use crate::wal_quarantine::WalQuarantineRecord;
pub use crate::wal_quarantine::build_wal_quarantine_record;
pub use crate::wal_quarantine::parse_wal_quarantine_record;

/// Canonical schema identifier for `ClusterActorRouter` quarantine replay capsules.
pub const QUARANTINE_CAPSULE_SCHEMA_V1: &str = "aspen.actor-quarantine-replay-capsule.v1";
/// Canonical Preserves record label for `ClusterActorRouter` quarantine replay capsules.
pub const QUARANTINE_CAPSULE_RECORD_LABEL: &str = "actor-quarantine-replay-capsule-v1";
const QUARANTINE_CAPSULE_FIELD_COUNT: usize = 16;

/// Reference snapshot of a turn's causal chain compared against a quarantine replay capsule.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QuarantineBaselineRefs {
    pub identity_ref: String,
    pub scheduler_ref: String,
    pub input_ref: String,
    pub effect_request_ref: String,
    pub effect_response_ref: String,
    pub policy_decision_ref: String,
    pub action_ref: String,
    pub receipt_ref: String,
    pub output_ref: String,
    pub after_state_ref: String,
}

/// Result of inspecting a [`QUARANTINE_CAPSULE_SCHEMA_V1`] record through `first_divergence`.
#[derive(Clone, Debug)]
pub struct QuarantineCapsuleInspection {
    pub capsule_ref: String,
    pub actor_id: String,
    pub node_id: String,
    pub placement_epoch: u64,
    pub failed_seq: u64,
    pub reason_kind: String,
    pub reason_detail: String,
    pub first_divergence: ReplayDivergenceKind,
    pub diagnostic_value: IoValue,
    pub diagnostic_ref: String,
}

/// Parses a canonical `actor-quarantine-replay-capsule-v1` record and computes its exact
/// [`ReplayDivergenceKind`] via [`crate::divergence::first_divergence_between_parts`].
pub fn inspect_quarantine_capsule_value(
    capsule_value: &IoValue,
    baseline: &QuarantineBaselineRefs,
) -> Result<QuarantineCapsuleInspection> {
    validate_baseline_refs(baseline)?;
    let capsule_ref = canonical_hash(capsule_value)?;
    let fields = capsule_value
        .collect_simple_record(QUARANTINE_CAPSULE_RECORD_LABEL, Some(QUARANTINE_CAPSULE_FIELD_COUNT))
        .ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("expected <actor-quarantine-replay-capsule-v1 ...>")
        })?;

    let schema = require_string(&fields[0], "quarantine.schema")?;
    if schema != QUARANTINE_CAPSULE_SCHEMA_V1 {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "unsupported quarantine capsule schema '{schema}'"
        )));
    }
    let actor_id = require_non_empty_string(&fields[1], "quarantine.actor_id")?;
    let node_id = require_non_empty_string(&fields[2], "quarantine.node_id")?;
    let placement_epoch = require_u64(&fields[3], "quarantine.placement_epoch")?;
    let failed_seq = require_u64(&fields[4], "quarantine.failed_seq")?;
    let reason_kind = require_non_empty_string(&fields[5], "quarantine.reason_kind")?;
    let reason_detail = require_string(&fields[6], "quarantine.reason_detail")?;

    let capsule_expected_state_ref = require_content_ref(&fields[7], "quarantine.expected_state_ref")?;
    let actual_state_ref = require_content_ref(&fields[8], "quarantine.actual_state_ref")?;
    let input_ref = require_content_ref(&fields[9], "quarantine.input_ref")?;
    let effect_request_ref = require_content_ref(&fields[10], "quarantine.effect_request_ref")?;
    let effect_response_ref = require_content_ref(&fields[11], "quarantine.effect_response_ref")?;
    let policy_decision_ref = require_content_ref(&fields[12], "quarantine.policy_decision_ref")?;
    let action_ref = require_content_ref(&fields[13], "quarantine.action_ref")?;
    let receipt_ref = require_content_ref(&fields[14], "quarantine.receipt_ref")?;
    let output_ref = require_content_ref(&fields[15], "quarantine.output_ref")?;

    // Always compare against the caller's trusted baseline — never let the untrusted capsule
    // overwrite baseline.after_state_ref.
    let expected_parts = parts_from_refs(baseline);

    let actual_parts = ReplayRunParts {
        identity: string(&baseline.identity_ref),
        identity_ref: baseline.identity_ref.clone(),
        scheduler_ref: baseline.scheduler_ref.clone(),
        input_ref,
        effect_request_ref,
        effect_response_ref,
        policy_decision_ref,
        action_ref,
        receipt_ref,
        output_ref,
        after_state_ref: actual_state_ref,
        turn_journal: string("quarantine-capsule"),
        turn_journal_ref: capsule_ref.clone(),
        effect_log: string("quarantine-capsule"),
        effect_log_ref: capsule_ref.clone(),
    };

    let base_divergence = first_divergence_between_parts(&expected_parts, &actual_parts);
    let divergence = if base_divergence != ReplayDivergenceKind::None {
        base_divergence
    } else if capsule_expected_state_ref != baseline.after_state_ref
        || capsule_expected_state_ref != actual_parts.after_state_ref
    {
        ReplayDivergenceKind::StateHash
    } else {
        ReplayDivergenceKind::None
    };

    let diagnostic_value = record("deterministic-first-divergence-v1", vec![
        string(DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA),
        record("capsule-ref", vec![string(&capsule_ref)]),
        record("actor-id", vec![string(&actor_id)]),
        record("node-id", vec![string(&node_id)]),
        record("placement-epoch", vec![u64_value(placement_epoch)]),
        record("failed-seq", vec![u64_value(failed_seq)]),
        record("reason-kind", vec![string(&reason_kind)]),
        record("first-divergence", vec![string(divergence.as_str())]),
        record("trusted-baseline-state-ref", vec![string(&expected_parts.after_state_ref)]),
        record("capsule-expected-state-ref", vec![string(&capsule_expected_state_ref)]),
        record("actual-state-ref", vec![string(&actual_parts.after_state_ref)]),
    ]);
    let diagnostic_ref = canonical_hash(&diagnostic_value)?;

    Ok(QuarantineCapsuleInspection {
        capsule_ref,
        actor_id,
        node_id,
        placement_epoch,
        failed_seq,
        reason_kind,
        reason_detail,
        first_divergence: divergence,
        diagnostic_value,
        diagnostic_ref,
    })
}

fn validate_baseline_refs(baseline: &QuarantineBaselineRefs) -> Result<()> {
    for r in [
        &baseline.identity_ref,
        &baseline.scheduler_ref,
        &baseline.input_ref,
        &baseline.effect_request_ref,
        &baseline.effect_response_ref,
        &baseline.policy_decision_ref,
        &baseline.action_ref,
        &baseline.receipt_ref,
        &baseline.output_ref,
        &baseline.after_state_ref,
    ] {
        validate_content_ref(r)?;
    }
    Ok(())
}

fn parts_from_refs(refs: &QuarantineBaselineRefs) -> ReplayRunParts {
    ReplayRunParts {
        identity: string(&refs.identity_ref),
        identity_ref: refs.identity_ref.clone(),
        scheduler_ref: refs.scheduler_ref.clone(),
        input_ref: refs.input_ref.clone(),
        effect_request_ref: refs.effect_request_ref.clone(),
        effect_response_ref: refs.effect_response_ref.clone(),
        policy_decision_ref: refs.policy_decision_ref.clone(),
        action_ref: refs.action_ref.clone(),
        receipt_ref: refs.receipt_ref.clone(),
        output_ref: refs.output_ref.clone(),
        after_state_ref: refs.after_state_ref.clone(),
        turn_journal: string("baseline"),
        turn_journal_ref: refs.receipt_ref.clone(),
        effect_log: string("baseline"),
        effect_log_ref: refs.effect_request_ref.clone(),
    }
}

fn require_string(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    value
        .as_string()
        .map(|s| s.as_ref().to_string())
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected string for {field}")))
}

fn require_non_empty_string(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    let text = require_string(value, field)?;
    if text.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(format!("{field} must be non-empty")));
    }
    Ok(text)
}

fn require_u64(value: &PreservesValue<IoValue>, field: &str) -> Result<u64> {
    value
        .as_u64()
        .and_then(std::result::Result::ok)
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected u64 for {field}")))
}

fn require_content_ref(value: &PreservesValue<IoValue>, field: &str) -> Result<String> {
    let text = require_string(value, field)?;
    validate_content_ref(&text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_baseline() -> QuarantineBaselineRefs {
        QuarantineBaselineRefs {
            identity_ref: DEFAULT_ARTIFACT_REF.to_string(),
            scheduler_ref: DEFAULT_CLOSURE_REF.to_string(),
            input_ref: DEFAULT_INITIAL_STATE_REF.to_string(),
            effect_request_ref: DEFAULT_SCHEMA_REF.to_string(),
            effect_response_ref: DEFAULT_POLICY_REF.to_string(),
            policy_decision_ref: DEFAULT_CAPABILITY_REF.to_string(),
            action_ref: DEFAULT_REVOCATION_REF.to_string(),
            receipt_ref: DEFAULT_HANDLER_PROFILE_REF.to_string(),
            output_ref: DEFAULT_SEED_REF.to_string(),
            after_state_ref: DEFAULT_RUNTIME_REF.to_string(),
        }
    }

    #[test]
    fn quarantine_capsule_inspection_pinpoints_first_divergence_deterministically() {
        let baseline = sample_baseline();
        let capsule = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            string(QUARANTINE_CAPSULE_SCHEMA_V1),
            string("actor-ledger"),
            string("node-c"),
            u64_value(2),
            u64_value(7),
            string("replay-divergence"),
            string("state hash mismatch"),
            string(DEFAULT_RUNTIME_REF),
            string(DEFAULT_TOOL_REF),
            string(&baseline.input_ref),
            string(&baseline.effect_request_ref),
            string(&baseline.effect_response_ref),
            string(&baseline.policy_decision_ref),
            string(&baseline.action_ref),
            string(&baseline.receipt_ref),
            string(&baseline.output_ref),
        ]);

        let inspection = inspect_quarantine_capsule_value(&capsule, &baseline).unwrap();
        assert_eq!(inspection.actor_id, "actor-ledger");
        assert_eq!(inspection.node_id, "node-c");
        assert_eq!(inspection.placement_epoch, 2);
        assert_eq!(inspection.failed_seq, 7);
        assert_eq!(inspection.first_divergence, ReplayDivergenceKind::StateHash);
        assert!(inspection.diagnostic_ref.starts_with("blake3:"));

        // Policy-decision mismatch reports PolicyDecision earlier in causal order than StateHash.
        let policy_capsule = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            string(QUARANTINE_CAPSULE_SCHEMA_V1),
            string("actor-trap"),
            string("node-b"),
            u64_value(1),
            u64_value(3),
            string("budget-exceeded"),
            string("fuel:observed=100001:limit=100000"),
            string(DEFAULT_RUNTIME_REF),
            string(DEFAULT_TOOL_REF),
            string(&baseline.input_ref),
            string(&baseline.effect_request_ref),
            string(&baseline.effect_response_ref),
            string(DEFAULT_TOOL_REF),
            string(&baseline.action_ref),
            string(&baseline.receipt_ref),
            string(&baseline.output_ref),
        ]);
        let policy_insp = inspect_quarantine_capsule_value(&policy_capsule, &baseline).unwrap();
        assert_eq!(policy_insp.first_divergence, ReplayDivergenceKind::PolicyDecision);
    }

    #[test]
    fn forged_capsule_matching_self_reported_expected_and_actual_still_fails_against_trusted_baseline() {
        let baseline = sample_baseline();
        // Forged capsule sets expected_state_ref == actual_state_ref == DEFAULT_TOOL_REF !=
        // baseline.after_state_ref.
        let forged = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            string(QUARANTINE_CAPSULE_SCHEMA_V1),
            string("actor-forged"),
            string("node-b"),
            u64_value(1),
            u64_value(5),
            string("replay-divergence"),
            string("forged-self-consistent"),
            string(DEFAULT_TOOL_REF),
            string(DEFAULT_TOOL_REF),
            string(&baseline.input_ref),
            string(&baseline.effect_request_ref),
            string(&baseline.effect_response_ref),
            string(&baseline.policy_decision_ref),
            string(&baseline.action_ref),
            string(&baseline.receipt_ref),
            string(&baseline.output_ref),
        ]);

        // Round-trip through canonical wire bytes to match ClusterActorRouter::canonical_value() transport.
        let wire = canonical_bytes(&forged).unwrap();
        let decoded = parse_canonical_bytes(&wire).unwrap();
        let insp = inspect_quarantine_capsule_value(&decoded, &baseline).unwrap();
        assert_eq!(insp.first_divergence, ReplayDivergenceKind::StateHash);
        assert_ne!(insp.first_divergence, ReplayDivergenceKind::None);

        // Also catch forged expected_state_ref even when actual_state_ref matches baseline.
        let forged_expected = record(QUARANTINE_CAPSULE_RECORD_LABEL, vec![
            string(QUARANTINE_CAPSULE_SCHEMA_V1),
            string("actor-forged-2"),
            string("node-c"),
            u64_value(2),
            u64_value(6),
            string("actor-trap"),
            string("forged-expected"),
            string(DEFAULT_TOOL_REF),
            string(&baseline.after_state_ref),
            string(&baseline.input_ref),
            string(&baseline.effect_request_ref),
            string(&baseline.effect_response_ref),
            string(&baseline.policy_decision_ref),
            string(&baseline.action_ref),
            string(&baseline.receipt_ref),
            string(&baseline.output_ref),
        ]);
        let insp2 = inspect_quarantine_capsule_value(&forged_expected, &baseline).unwrap();
        assert_eq!(insp2.first_divergence, ReplayDivergenceKind::StateHash);
    }
}
