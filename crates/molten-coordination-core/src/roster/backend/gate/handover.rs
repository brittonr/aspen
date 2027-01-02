//! Engine switchover receipts: moving the registry to another admitted engine at a later epoch.

// r[impl molten.consensus.engine_switchover_receipts]
// r[impl molten.testing.consensus_switchover_fixtures]
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub fn consensus_engine_switchover_receipt(
    input: &super::types::ConsensusEngineSwitchoverInput,
) -> crate::roster::denial::Result<super::types::ConsensusEngineSwitchoverReceipt> {
    consensus_engine_switchover_receipt_for_environment(input, super::CONSENSUS_ENVIRONMENT_PRODUCTION)
}

pub fn consensus_engine_model_switchover_receipt(
    input: &super::types::ConsensusEngineSwitchoverInput,
) -> crate::roster::denial::Result<super::types::ConsensusEngineSwitchoverReceipt> {
    consensus_engine_switchover_receipt_for_environment(input, super::CONSENSUS_ENVIRONMENT_MODEL)
}

fn consensus_engine_switchover_receipt_for_environment(
    input: &super::types::ConsensusEngineSwitchoverInput,
    requested_environment: &str,
) -> crate::roster::denial::Result<super::types::ConsensusEngineSwitchoverReceipt> {
    validate_switchover_input(input)?;
    let registry = super::catalog::default_consensus_engine_registry()?;
    let target_admission =
        super::intake::admit_consensus_engine(&registry, &super::types::ConsensusEngineAdmissionInput {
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
    crate::roster::screening::ensure_count_at_most(
        crate::roster::screening::CountLimit {
            actual: diagnostics.len(),
            maximum: crate::roster::MAX_RAFT_DIAGNOSTICS,
        },
        "consensus switchover diagnostics",
    )?;
    let decision = super::pass_or_deny(diagnostics.is_empty());
    let value = consensus_engine_switchover_receipt_value(input, SwitchoverReceiptOutcome {
        decision,
        diagnostics: &diagnostics,
        target_admission_ref: &target_admission.receipt_ref,
    });
    debug_assert_eq!(diagnostics.is_empty(), decision == super::ENGINE_DECISION_PASS);
    debug_assert!(diagnostics.len() <= crate::roster::MAX_RAFT_DIAGNOSTICS);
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

fn validate_switchover_input(
    input: &super::types::ConsensusEngineSwitchoverInput,
) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_algorithm_name(&input.source_profile)?;
    crate::roster::screening::validate_algorithm_name(&input.target_profile)?;
    crate::roster::screening::validate_non_empty(
        &input.source_version,
        crate::roster::screening::RegistryLabel("source consensus profile version"),
    )?;
    crate::roster::screening::validate_non_empty(
        &input.target_version,
        crate::roster::screening::RegistryLabel("target consensus profile version"),
    )?;
    crate::roster::screening::require_ref(
        &input.source_state_ref,
        crate::roster::screening::RegistryLabel("switchover source state ref"),
    )?;
    crate::roster::screening::require_ref(
        &input.target_bootstrap_state_ref,
        crate::roster::screening::RegistryLabel("switchover target bootstrap state ref"),
    )?;
    crate::roster::screening::validate_refs(&input.membership_refs, "switchover membership ref")?;
    crate::roster::screening::validate_refs(&input.placement_refs, "switchover placement ref")?;
    crate::roster::screening::validate_refs(&input.replay_conformance_refs, "switchover replay conformance ref")?;
    crate::roster::screening::validate_refs(&input.currentness_evidence_refs, "switchover currentness ref")?;
    crate::roster::screening::validate_refs(&input.operator_approval_refs, "switchover operator approval ref")?;
    crate::roster::screening::validate_non_empty(
        &input.rollback_posture,
        crate::roster::screening::RegistryLabel("switchover rollback posture"),
    )?;
    debug_assert!(!input.source_profile.is_empty());
    debug_assert!(!input.target_profile.is_empty());
    Ok(())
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
    debug_assert!(!target_admission.receipt_ref.is_empty());
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    diagnostics
}

struct SwitchoverReceiptOutcome<'a> {
    decision: &'a str,
    diagnostics: &'a [String],
    target_admission_ref: &'a str,
}

fn consensus_engine_switchover_receipt_value(
    input: &super::types::ConsensusEngineSwitchoverInput,
    outcome: SwitchoverReceiptOutcome<'_>,
) -> molten_preserves_core::model::PackedValue {
    molten_preserves_core::build::record("consensus-engine-switchover-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_ENGINE_SWITCHOVER_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(outcome.decision)]),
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
            outcome.diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("target-engine-admitted", outcome.decision),
            ("fencing-epoch-advanced", outcome.decision),
            ("replay-conformance-bound", super::pass_or_deny(!input.replay_conformance_refs.is_empty())),
            ("rollback-posture-declared", super::ENGINE_DECISION_PASS),
            ("target-admission-receipt", super::pass_or_deny(!outcome.target_admission_ref.is_empty())),
        ]),
    ])
}

pub fn parse_consensus_engine_switchover_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::types::ConsensusEngineSwitchoverReceipt> {
    let fields = crate::roster::columns::record_fields_or(
        value,
        crate::roster::screening::RegistryLabel("consensus-engine-switchover-receipt-v1"),
        super::CONSENSUS_ENGINE_SWITCHOVER_FIELD_COUNT,
        "expected <consensus-engine-switchover-receipt-v1 ...>",
    )?;
    crate::roster::columns::require_schema(
        &fields[0],
        super::CONSENSUS_ENGINE_SWITCHOVER_RECEIPT_SCHEMA,
        crate::roster::screening::RegistryLabel("consensus switchover schema"),
    )?;
    crate::roster::columns::require_check(
        &crate::roster::columns::parse_checks(&fields[15])?,
        "fencing-epoch-advanced",
        crate::roster::screening::RegistryLabel("consensus switchover receipt"),
    )?;
    let [source_profile, _] = crate::roster::columns::record_fields_or(
        &fields[2],
        crate::roster::screening::RegistryLabel("source"),
        2,
        "expected consensus switchover source",
    )?
    else {
        return Err(crate::roster::denial::RegistryError::Denied("expected consensus switchover source"));
    };
    let [target_profile, _] = crate::roster::columns::record_fields_or(
        &fields[3],
        crate::roster::screening::RegistryLabel("target"),
        2,
        "expected consensus switchover target",
    )?
    else {
        return Err(crate::roster::denial::RegistryError::Denied("expected consensus switchover target"));
    };
    debug_assert_eq!(u64::try_from(fields.len()).ok(), Some(super::CONSENSUS_ENGINE_SWITCHOVER_FIELD_COUNT));
    debug_assert!(fields.len() > 14);
    Ok(super::types::ConsensusEngineSwitchoverReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(value),
        decision: crate::roster::columns::record_string(&fields[1], "decision")?,
        source_profile: crate::roster::columns::required_string(source_profile, "source profile")?,
        target_profile: crate::roster::columns::required_string(target_profile, "target profile")?,
        target_engine_epoch: crate::roster::columns::record_u64(&fields[5], "target-epoch")?,
        diagnostics: crate::roster::columns::parse_string_sequence(&fields[14], "diagnostics")?,
        value: value.clone(),
    })
}
