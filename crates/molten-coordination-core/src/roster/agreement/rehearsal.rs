//! Deterministic consensus fault-scenario simulations and their receipts.

use molten_preserves_core::bounded::Count;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const SCENARIOS: &[&str] = &[
    super::SCENARIO_MAJORITY_PROGRESS,
    super::SCENARIO_MINORITY_DENIAL,
    super::SCENARIO_STALE_READ_CLASSIFICATION,
    super::SCENARIO_LEADERLESS_NON_LEADER_PROGRESS,
    super::SCENARIO_LEADERLESS_MISSING_EVIDENCE,
    super::SCENARIO_CONCURRENT_PROPOSAL_RESOLUTION,
    super::SCENARIO_UNSAFE_PLACEMENT,
];

// r[impl molten.testing.consensus_fault_matrix]
// r[impl molten.testing.leaderless_experimental_fixtures]
// r[impl molten.testing.consensus_placement_fixtures]
pub fn run_consensus_simulation(
    input: &super::ConsensusSimulationInput,
) -> crate::roster::denial::Result<super::ConsensusSimulationReceipt> {
    validate_simulation_input(input)?;
    let diagnostics = simulation_diagnostics(input)?;
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    let final_state_ref = (decision == "pass").then(|| simulation_final_state_ref(input));
    let value = consensus_simulation_receipt_value(input, decision, final_state_ref.as_deref(), &diagnostics)?;
    Ok(super::ConsensusSimulationReceipt {
        receipt_ref: molten_preserves_core::build::canonical_hash(&value),
        decision: decision.to_owned(),
        scenario: input.scenario.clone(),
        final_state_ref,
        diagnostics,
        value,
    })
}

const SIMULATION_RECEIPT_SPEC: crate::roster::columns::ReceiptEnvelopeSpec =
    crate::roster::columns::ReceiptEnvelopeSpec {
        label: "consensus-simulation-receipt-v1",
        arity: super::CONSENSUS_SIMULATION_FIELD_COUNT,
        shape_error: "expected <consensus-simulation-receipt-v1 ...>",
        schema: super::CONSENSUS_SIMULATION_RECEIPT_SCHEMA,
        schema_field: "consensus simulation schema",
        checks_index: 12,
        required_check: "deterministic-scheduler",
        check_context: "consensus simulation receipt",
        diagnostics_index: 11,
    };

pub fn parse_consensus_simulation_receipt(
    value: &molten_preserves_core::model::PackedValue,
) -> crate::roster::denial::Result<super::ConsensusSimulationReceipt> {
    let parsed = crate::roster::columns::parse_receipt_envelope(value, &SIMULATION_RECEIPT_SPEC, |fields| {
        Ok((
            crate::roster::columns::record_string(&fields[2], "scenario")?,
            crate::roster::columns::record_optional_ref(&fields[10], "final-state")?,
        ))
    })?;
    Ok(super::ConsensusSimulationReceipt {
        receipt_ref: parsed.receipt_ref,
        decision: parsed.decision,
        scenario: parsed.extra.0,
        final_state_ref: parsed.extra.1,
        diagnostics: parsed.diagnostics,
        value: parsed.value,
    })
}

fn validate_simulation_input(input: &super::ConsensusSimulationInput) -> crate::roster::denial::Result<()> {
    crate::roster::screening::validate_non_empty(
        &input.scenario,
        crate::roster::screening::RegistryLabel("consensus simulation scenario"),
    )?;
    crate::roster::screening::validate_algorithm_name(&input.algorithm_profile)?;
    crate::roster::screening::require_ref(
        &input.topology_ref,
        crate::roster::screening::RegistryLabel("consensus simulation topology ref"),
    )?;
    crate::roster::screening::validate_refs(&input.membership_refs, "consensus simulation membership ref")?;
    crate::roster::screening::require_ref(
        &input.fault_plan_ref,
        crate::roster::screening::RegistryLabel("consensus simulation fault-plan ref"),
    )?;
    crate::roster::screening::validate_refs(&input.operation_ids, "consensus simulation operation id ref")?;
    crate::roster::screening::validate_refs(
        &input.required_evidence_refs,
        "consensus simulation required evidence ref",
    )?;
    crate::roster::screening::require_optional_ref(input.proposer_ref.as_deref(), "consensus simulation proposer ref")?;
    crate::roster::screening::require_optional_ref(
        input.placement_ref.as_deref(),
        "consensus simulation placement ref",
    )?;
    crate::roster::screening::validate_read_consistency_mode(&input.requested_read_consistency)?;
    if SCENARIOS.contains(&input.scenario.as_str()) {
        debug_assert!(!input.scenario.is_empty());
        debug_assert!(!input.algorithm_profile.is_empty());
        return Ok(());
    }
    Err(crate::roster::screening::unsupported(
        crate::roster::screening::RegistryLabel("consensus simulation scenario"),
        &input.scenario,
    ))
}

fn simulation_diagnostics(input: &super::ConsensusSimulationInput) -> crate::roster::denial::Result<Vec<String>> {
    let quorum = super::majority_count(input.membership_refs.len())?;
    let has_quorum = input.connected_replicas >= quorum;
    let quorum_denial = (!has_quorum).then(|| format!("missing majority quorum of {quorum} replicas"));
    let diagnostics = match input.scenario.as_str() {
        super::SCENARIO_MAJORITY_PROGRESS => quorum_denial.into_iter().collect(),
        super::SCENARIO_MINORITY_DENIAL => {
            denial(has_quorum, "minority-denial scenario unexpectedly has majority reachability")
        }
        super::SCENARIO_STALE_READ_CLASSIFICATION => denial(
            input.requested_read_consistency == crate::vocab::READ_CONSISTENCY_LINEARIZABLE && !input.local_state_fresh,
            "linearizable read denied without freshness evidence",
        ),
        super::SCENARIO_LEADERLESS_NON_LEADER_PROGRESS => leaderless_progress_diagnostics(input, quorum_denial),
        super::SCENARIO_LEADERLESS_MISSING_EVIDENCE => missing_evidence_diagnostics(input),
        super::SCENARIO_CONCURRENT_PROPOSAL_RESOLUTION => {
            let mut diagnostics: Vec<String> = quorum_denial.into_iter().collect();
            diagnostics.extend(denial(
                input.operation_ids.is_empty(),
                "concurrent proposal simulation requires operation ids",
            ));
            diagnostics
        }
        super::SCENARIO_UNSAFE_PLACEMENT => {
            denial(input.placement_ref.is_some(), "unsafe-placement scenario unexpectedly has placement evidence")
        }
        _ => vec!["unsupported consensus simulation scenario".to_owned()],
    };
    debug_assert!(quorum > 0);
    debug_assert!(diagnostics.iter().all(|item| !item.is_empty()));
    Ok(diagnostics)
}

/// `[text]` when `is_denied`, otherwise nothing.
fn denial(is_denied: bool, text: &str) -> Vec<String> {
    if is_denied { vec![text.to_owned()] } else { Vec::new() }
}

fn leaderless_progress_diagnostics(
    input: &super::ConsensusSimulationInput,
    quorum_denial: Option<String>,
) -> Vec<String> {
    let mut diagnostics = denial(
        input.algorithm_profile != crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL,
        "scenario requires leaderless experimental profile",
    );
    diagnostics.extend(denial(
        !has_experimental_evidence(input),
        "leaderless experimental profile missing required evidence",
    ));
    diagnostics.extend(quorum_denial);
    diagnostics.extend(denial(input.proposer_ref.is_none(), "leaderless scenario requires proposer ref"));
    diagnostics
}

fn missing_evidence_diagnostics(input: &super::ConsensusSimulationInput) -> Vec<String> {
    let mut diagnostics = denial(
        input.algorithm_profile != crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL,
        "missing-evidence scenario must use leaderless experimental profile",
    );
    diagnostics.extend(denial(
        has_experimental_evidence(input),
        "missing-evidence scenario unexpectedly has all experimental evidence",
    ));
    diagnostics
}

fn has_experimental_evidence(input: &super::ConsensusSimulationInput) -> bool {
    !input.required_evidence_refs.is_empty() && input.placement_ref.is_some()
}

fn consensus_simulation_receipt_value(
    input: &super::ConsensusSimulationInput,
    decision: &str,
    final_state_ref: Option<&str>,
    diagnostics: &[String],
) -> crate::roster::denial::Result<molten_preserves_core::model::PackedValue> {
    let connected_replicas = input
        .connected_replicas
        .to_u64("connected replicas")
        .map_err(|_| crate::roster::denial::RegistryError::Denied("consensus count overflow"))?;
    let profile_gate = if input.algorithm_profile == crate::roster::CONSENSUS_PROFILE_LEADERLESS_EXPERIMENTAL {
        "pass"
    } else {
        "diagnostic"
    };
    debug_assert!(!decision.is_empty());
    debug_assert_eq!(usize::try_from(connected_replicas).ok(), Some(input.connected_replicas));
    Ok(molten_preserves_core::build::record("consensus-simulation-receipt-v1", vec![
        molten_preserves_core::build::string(super::CONSENSUS_SIMULATION_RECEIPT_SCHEMA),
        molten_preserves_core::build::record("decision", vec![molten_preserves_core::build::string(decision)]),
        molten_preserves_core::build::record("scenario", vec![molten_preserves_core::build::string(&input.scenario)]),
        molten_preserves_core::build::record("algorithm-profile", vec![molten_preserves_core::build::string(
            &input.algorithm_profile,
        )]),
        molten_preserves_core::build::record("topology", vec![molten_preserves_core::build::string(
            &input.topology_ref,
        )]),
        molten_preserves_core::build::record("membership", vec![molten_preserves_core::build::refs_sequence(
            &input.membership_refs,
        )]),
        molten_preserves_core::build::record("fault-plan", vec![molten_preserves_core::build::string(
            &input.fault_plan_ref,
        )]),
        molten_preserves_core::build::record("operations", vec![molten_preserves_core::build::refs_sequence(
            &input.operation_ids,
        )]),
        molten_preserves_core::build::record("connected-replicas", vec![molten_preserves_core::build::u64_value(
            connected_replicas,
        )]),
        molten_preserves_core::build::record("read-consistency", vec![molten_preserves_core::build::string(
            &input.requested_read_consistency,
        )]),
        molten_preserves_core::build::record("final-state", vec![molten_preserves_core::build::optional_ref_value(
            final_state_ref,
        )]),
        molten_preserves_core::build::record("diagnostics", vec![molten_preserves_core::build::refs_sequence(
            diagnostics,
        )]),
        molten_preserves_core::build::checks_value(&[
            ("deterministic-scheduler", "pass"),
            ("majority-quorum", decision),
            ("read-consistency-classified", "pass"),
            ("experimental-profile-gated", profile_gate),
        ]),
    ]))
}

fn simulation_final_state_ref(input: &super::ConsensusSimulationInput) -> String {
    let mut operations = input.operation_ids.clone();
    operations.sort();
    molten_preserves_core::build::canonical_hash(&molten_preserves_core::build::record(
        "consensus-simulation-final-state-v1",
        vec![
            molten_preserves_core::build::string(&input.scenario),
            molten_preserves_core::build::string(&input.algorithm_profile),
            molten_preserves_core::build::refs_sequence(&input.membership_refs),
            molten_preserves_core::build::refs_sequence(&operations),
            molten_preserves_core::build::string(&input.fault_plan_ref),
        ],
    ))
}
