//! Engine switchover receipts: moving the registry to another admitted engine at a later epoch.

use crate::registry::MAX_RAFT_DIAGNOSTICS;
use crate::registry::error::RegistryError;
use crate::registry::error::Result;
use crate::registry::fields::parse_checks;
use crate::registry::fields::parse_string_sequence;
use crate::registry::fields::record_fields_or;
use crate::registry::fields::record_string;
use crate::registry::fields::record_u64;
use crate::registry::fields::require_check;
use crate::registry::fields::require_schema;
use crate::registry::fields::required_string;
use crate::registry::validate::ensure_count_at_most;
use crate::registry::validate::require_ref;
use crate::registry::validate::validate_algorithm_name;
use crate::registry::validate::validate_non_empty;
use crate::registry::validate::validate_refs;

// r[impl molten.consensus.engine_switchover_receipts]
// r[impl molten.testing.consensus_switchover_fixtures]
pub fn consensus_engine_switchover_receipt(
    input: &super::types::ConsensusEngineSwitchoverInput,
) -> Result<super::types::ConsensusEngineSwitchoverReceipt> {
    consensus_engine_switchover_receipt_for_environment(input, super::CONSENSUS_ENVIRONMENT_PRODUCTION)
}

pub fn consensus_engine_model_switchover_receipt(
    input: &super::types::ConsensusEngineSwitchoverInput,
) -> Result<super::types::ConsensusEngineSwitchoverReceipt> {
    consensus_engine_switchover_receipt_for_environment(input, super::CONSENSUS_ENVIRONMENT_MODEL)
}

fn consensus_engine_switchover_receipt_for_environment(
    input: &super::types::ConsensusEngineSwitchoverInput,
    requested_environment: &str,
) -> Result<super::types::ConsensusEngineSwitchoverReceipt> {
    validate_switchover_input(input)?;
    let registry = super::descriptor::default_consensus_engine_registry()?;
    let target_admission =
        super::admission::admit_consensus_engine(&registry, &super::types::ConsensusEngineAdmissionInput {
            algorithm_profile: input.target_profile.clone(),
            profile_version: input.target_version.clone(),
            requested_environment: requested_environment.to_owned(),
            requested_read_consistency: crate::vocab::READ_CONSISTENCY_LOCAL_COMMITTED.to_owned(),
            required_capabilities: [
                super::ENGINE_CAPABILITY_PROPOSAL,
                super::ENGINE_CAPABILITY_LOCAL_COMMITTED_READ,
                super::ENGINE_CAPABILITY_SWITCHOVER,
            ]
            .map(str::to_owned)
            .to_vec(),
        })?;
    let diagnostics = switchover_diagnostics(input, &target_admission);
    ensure_count_at_most(diagnostics.len(), MAX_RAFT_DIAGNOSTICS, "consensus switchover diagnostics")?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = consensus_engine_switchover_receipt_value(input, decision, &diagnostics, &target_admission.receipt_ref);
    Ok(super::types::ConsensusEngineSwitchoverReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        source_profile: input.source_profile.clone(),
        target_profile: input.target_profile.clone(),
        target_engine_epoch: input.target_engine_epoch,
        diagnostics,
        value,
    })
}

fn validate_switchover_input(input: &super::types::ConsensusEngineSwitchoverInput) -> Result<()> {
    validate_algorithm_name(&input.source_profile)?;
    validate_algorithm_name(&input.target_profile)?;
    validate_non_empty(&input.source_version, "source consensus profile version")?;
    validate_non_empty(&input.target_version, "target consensus profile version")?;
    require_ref(&input.source_state_ref, "switchover source state ref")?;
    require_ref(&input.target_bootstrap_state_ref, "switchover target bootstrap state ref")?;
    validate_refs(&input.membership_refs, "switchover membership ref")?;
    validate_refs(&input.placement_refs, "switchover placement ref")?;
    validate_refs(&input.replay_conformance_refs, "switchover replay conformance ref")?;
    validate_refs(&input.currentness_evidence_refs, "switchover currentness ref")?;
    validate_refs(&input.operator_approval_refs, "switchover operator approval ref")?;
    validate_non_empty(&input.rollback_posture, "switchover rollback posture")
}

fn switchover_diagnostics(
    input: &super::types::ConsensusEngineSwitchoverInput,
    target_admission: &super::types::ConsensusEngineAdmissionReceipt,
) -> Vec<String> {
    let mut diagnostics = Vec::new();
    if input.source_profile == input.target_profile && input.source_version == input.target_version {
        diagnostics.push("switchover target must differ from source profile/version".to_owned());
    }
    if input.target_engine_epoch <= input.active_engine_epoch {
        diagnostics.push(format!(
            "target engine epoch {} must advance active epoch {}",
            input.target_engine_epoch, input.active_engine_epoch
        ));
    }
    let missing = [
        (input.membership_refs.is_empty(), "switchover requires membership/config refs"),
        (input.placement_refs.is_empty(), "switchover requires placement refs"),
        (input.replay_conformance_refs.is_empty(), "switchover requires replay/conformance evidence"),
        (input.currentness_evidence_refs.is_empty(), "switchover requires current source-state evidence"),
        (input.operator_approval_refs.is_empty(), "switchover requires operator approval refs"),
    ];
    diagnostics.extend(missing.iter().filter(|(is_missing, _)| *is_missing).map(|(_, text)| (*text).to_owned()));
    if !super::SUPPORTED_SWITCHOVER_ROLLBACK_POSTURES.contains(&input.rollback_posture.as_str()) {
        diagnostics.push(format!("unsupported switchover rollback posture {}", input.rollback_posture));
    }
    if target_admission.decision != super::ENGINE_DECISION_PASS {
        diagnostics.push(format!("target engine admission denied: {}", target_admission.diagnostics.join(";")));
    }
    diagnostics
}

fn consensus_engine_switchover_receipt_value(
    input: &super::types::ConsensusEngineSwitchoverInput,
    decision: &str,
    diagnostics: &[String],
    target_admission_ref: &str,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("consensus-engine-switchover-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_SWITCHOVER_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("source", vec![
            molten_preserves_core::build::string(&input.source_profile),
            molten_preserves_core::build::string(&input.source_version),
        ]),
        molten_preserves_core::build::record("target", vec![
            molten_preserves_core::build::string(&input.target_profile),
            molten_preserves_core::build::string(&input.target_version),
        ]),
        molten_preserves_core::build::record("active-epoch", vec![molten_preserves_core::build::u64_value(
            input.active_engine_epoch,
        )]),
        molten_preserves_core::build::record("target-epoch", vec![molten_preserves_core::build::u64_value(
            input.target_engine_epoch,
        )]),
        molten_preserves_core::build::record("source-state", vec![molten_preserves_core::build::string(
            &input.source_state_ref,
        )]),
        molten_preserves_core::build::record("target-bootstrap", vec![molten_preserves_core::build::string(
            &input.target_bootstrap_state_ref,
        )]),
        molten_preserves_core::build::record("membership", vec![molten_preserves_core::build::refs_sequence(
            &input.membership_refs,
        )]),
        molten_preserves_core::build::record("placement", vec![molten_preserves_core::build::refs_sequence(
            &input.placement_refs,
        )]),
        molten_preserves_core::build::record("replay-conformance", vec![molten_preserves_core::build::refs_sequence(
            &input.replay_conformance_refs,
        )]),
        molten_preserves_core::build::record("currentness", vec![molten_preserves_core::build::refs_sequence(
            &input.currentness_evidence_refs,
        )]),
        molten_preserves_core::build::record("operator-approval", vec![molten_preserves_core::build::refs_sequence(
            &input.operator_approval_refs,
        )]),
        molten_preserves_core::build::record("rollback", vec![molten_preserves_core::build::string(
            &input.rollback_posture,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("target-engine-admitted", decision),
            ("fencing-epoch-advanced", decision),
            ("replay-conformance-bound", super::pass_or_deny(!input.replay_conformance_refs.is_empty())),
            ("rollback-posture-declared", super::ENGINE_DECISION_PASS),
            ("target-admission-receipt", super::pass_or_deny(!target_admission_ref.is_empty())),
        ]),
    ])
}

pub fn parse_consensus_engine_switchover_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> Result<super::types::ConsensusEngineSwitchoverReceipt> {
    let fields = record_fields_or(
        value,
        "consensus-engine-switchover-receipt-v1",
        super::CONSENSUS_ENGINE_SWITCHOVER_FIELD_COUNT,
        "expected <consensus-engine-switchover-receipt-v1 ...>",
    )?;
    require_schema(&fields[0], super::CONSENSUS_ENGINE_SWITCHOVER_RECEIPT_SCHEMA, "consensus switchover schema")?;
    require_check(&parse_checks(&fields[15])?, "fencing-epoch-advanced", "consensus switchover receipt")?;
    let [source_profile, _] = record_fields_or(&fields[2], "source", 2, "expected consensus switchover source")? else {
        return Err(RegistryError::Denied("expected consensus switchover source"));
    };
    let [target_profile, _] = record_fields_or(&fields[3], "target", 2, "expected consensus switchover target")? else {
        return Err(RegistryError::Denied("expected consensus switchover target"));
    };
    Ok(super::types::ConsensusEngineSwitchoverReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision: record_string(&fields[1], "decision")?,
        source_profile: required_string(source_profile, "source profile")?,
        target_profile: required_string(target_profile, "target profile")?,
        target_engine_epoch: record_u64(&fields[5], "target-epoch")?,
        diagnostics: parse_string_sequence(&fields[14], "diagnostics")?,
        value: value.clone(),
    })
}
