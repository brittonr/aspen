// r[impl molten.fabric_simulation.live_differential]
// r[impl molten.fabric_simulation.differential_results]
use super::*;

pub fn execution_differential(input: ExecutionDifferentialInput<'_>) -> crate::failures::Result<ExecutionDifferential> {
    let ExecutionDifferentialInput {
        workload,
        simulation_side_ref,
        live_side_ref,
        simulated,
        live,
    } = input;
    for reference in [workload.workload_ref.as_str(), simulation_side_ref, live_side_ref] {
        crate::codec::validate_content_ref(reference)?;
    }
    let decision = match live {
        Some(classes) => evaluate_live_differential(workload, simulated, classes),
        None => adapter_unavailable(workload),
    };
    let steps = execution_steps_value(workload, simulated, live);
    debug_assert_eq!(steps.len(), workload.steps.len());
    debug_assert!(!decision.result_kind().is_empty());
    let parts = execution_decision_parts(&decision)?;
    let value = crate::codec::record("fabric-simulation-execution-differential-v1", vec![
        crate::codec::string(FABRIC_SIMULATION_EXECUTION_DIFFERENTIAL_SCHEMA),
        field("result-kind", crate::codec::string(decision.result_kind())),
        field("workload-ref", crate::codec::string(&workload.workload_ref)),
        field("simulation-side-ref", crate::codec::string(simulation_side_ref)),
        field("live-side-ref", crate::codec::string(live_side_ref)),
        field("steps", crate::codec::sequence(steps)),
        field("divergences", crate::codec::sequence(parts.divergences)),
        field("ordering-divergences", crate::codec::sequence(parts.ordering)),
        field("incomplete", crate::codec::sequence(parts.incomplete)),
        field("failure", parts.failure),
        checks(&EXECUTION_DIFFERENTIAL_NON_CLAIMS),
    ]);
    Ok(ExecutionDifferential {
        report_ref: crate::codec::canonical_hash(&value)?,
        result_kind: decision.result_kind(),
        workload_ref: workload.workload_ref.clone(),
        simulation_side_ref: simulation_side_ref.to_string(),
        live_side_ref: live_side_ref.to_string(),
        decision,
        value,
    })
}

fn execution_steps_value(
    workload: &LiveWorkload,
    simulated: &[Option<OutcomeClass>],
    live: Option<&[Option<OutcomeClass>]>,
) -> Vec<preserves::IOValue> {
    workload
        .steps
        .iter()
        .enumerate()
        .map(|(index, step)| {
            crate::codec::record("fabric-simulation-execution-step-v1", vec![
                field("sequence", crate::codec::u64_value(step.sequence)),
                field("class", crate::codec::string(step.class.as_str())),
                field("permitted", strings_value(step.permitted.iter().map(|class| class.as_str()))),
                field("simulated", optional_class(simulated.get(index).copied().flatten())),
                field("live", optional_class(live.and_then(|classes| classes.get(index).copied().flatten()))),
            ])
        })
        .collect()
}

struct ExecutionDecisionParts {
    divergences: Vec<preserves::IOValue>,
    ordering: Vec<preserves::IOValue>,
    incomplete: Vec<preserves::IOValue>,
    failure: preserves::IOValue,
}

fn execution_decision_parts(decision: &LiveDifferentialDecision) -> crate::failures::Result<ExecutionDecisionParts> {
    let mut divergences = Vec::new();
    let mut ordering = Vec::new();
    let mut incomplete = Vec::new();
    if let LiveDifferentialDecision::PermittedDivergence {
        divergences: recorded,
        ordering: recorded_ordering,
    } = decision
    {
        for divergence in recorded {
            divergences.push(divergence_value(divergence)?);
        }
        for divergence in recorded_ordering {
            ordering.push(ordering_value(divergence));
        }
    }
    if let LiveDifferentialDecision::Incomplete {
        incomplete: recorded,
        divergences: recorded_divergences,
    } = decision
    {
        for step in recorded {
            incomplete.push(incomplete_value(step)?);
        }
        for divergence in recorded_divergences {
            divergences.push(divergence_value(divergence)?);
        }
    }
    let failure = match decision {
        LiveDifferentialDecision::Failure { outcome } => {
            crate::codec::record("some", vec![crate::codec::record("unpermitted-outcome", vec![
                field("step", u64_len(outcome.step)?),
                field("simulated", crate::codec::string(outcome.simulated.as_str())),
                field("live", crate::codec::string(outcome.live.as_str())),
            ])])
        }
        LiveDifferentialDecision::Agreement { .. }
        | LiveDifferentialDecision::PermittedDivergence { .. }
        | LiveDifferentialDecision::Incomplete { .. } => crate::codec::record("none", Vec::new()),
    };
    debug_assert!(preserves::ValueImpl::is_record(&failure));
    debug_assert!(ordering.is_empty() || matches!(decision, LiveDifferentialDecision::PermittedDivergence { .. }));
    Ok(ExecutionDecisionParts {
        divergences,
        ordering,
        incomplete,
        failure,
    })
}

// r[impl molten.fabric_simulation.differential_evidence]
pub fn differential_evidence(input: DifferentialEvidenceInput<'_>) -> crate::failures::Result<DifferentialEvidence> {
    let DifferentialEvidenceInput { structural, execution } = input;
    if structural.report_ref == execution.report_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "structural and execution differentials must have distinct identities",
        ));
    }
    for reference in [
        structural.report_ref.as_str(),
        execution.report_ref.as_str(),
        execution.workload_ref.as_str(),
    ] {
        crate::codec::validate_content_ref(reference)?;
    }
    let incomplete_count = if let LiveDifferentialDecision::Incomplete { incomplete, .. } = &execution.decision {
        incomplete.len()
    } else {
        0
    };
    let value = crate::codec::record("fabric-simulation-differential-evidence-v1", vec![
        crate::codec::string(FABRIC_SIMULATION_DIFFERENTIAL_EVIDENCE_SCHEMA),
        field("structural-ref", crate::codec::string(&structural.report_ref)),
        field("execution-ref", crate::codec::string(&execution.report_ref)),
        field("workload-ref", crate::codec::string(&execution.workload_ref)),
        field(
            "structural-result",
            crate::codec::string(if structural.equivalent {
                "agreement"
            } else {
                "structural-difference"
            }),
        ),
        field("execution-result", crate::codec::string(execution.result_kind)),
        field("incomplete-count", u64_len(incomplete_count)?),
        checks(&EXECUTION_DIFFERENTIAL_NON_CLAIMS),
    ]);
    debug_assert_ne!(structural.report_ref, execution.report_ref);
    debug_assert!(!execution.result_kind.is_empty());
    Ok(DifferentialEvidence {
        evidence_ref: crate::codec::canonical_hash(&value)?,
        structural_ref: structural.report_ref.clone(),
        execution_ref: execution.report_ref.clone(),
        workload_ref: execution.workload_ref.clone(),
        value,
    })
}

fn optional_class(class: Option<OutcomeClass>) -> preserves::IOValue {
    optional_string(class.map(OutcomeClass::as_str))
}

fn divergence_value(divergence: &PermittedDivergence) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("permitted-divergence-v1", vec![
        field("step", u64_len(divergence.step)?),
        field("simulated", crate::codec::string(divergence.simulated.as_str())),
        field("live", crate::codec::string(divergence.live.as_str())),
    ]))
}

fn ordering_value(divergence: &OrderingDivergence) -> preserves::IOValue {
    crate::codec::record("ordering-divergence-v1", vec![
        field("key", crate::codec::string(&divergence.key)),
        field("simulated", strings_value(divergence.simulated.iter().map(|class| class.as_str()))),
        field("live", strings_value(divergence.live.iter().map(|class| class.as_str()))),
    ])
}

fn incomplete_value(step: &IncompleteStep) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("incomplete-step-v1", vec![
        field("step", u64_len(step.step)?),
        field("side", crate::codec::string(step.side.as_str())),
        field("reason", crate::codec::string(step.reason.as_str())),
    ]))
}
