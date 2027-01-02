use super::*;

pub(super) type HarnessDivergence = crate::failures::HarnessDivergence;
pub(super) type Failure = crate::failures::Failure;
pub(super) type Result<T> = crate::failures::Result<T>;
pub(super) type RuntimeObserver = crate::engine::RuntimeObserver;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HarnessRun {
    pub report_value: preserves::IOValue,
    pub report_ref: String,
    pub suite_ref: String,
    pub initial_state_hash: String,
    pub final_state_hash: String,
    pub status: String,
}

pub fn run_suite_value(value: &preserves::IOValue) -> Result<HarnessRun> {
    run_suite(&super::super::schema::parse_suite(value)?)
}

pub fn run_suite(suite: &super::super::schema::Suite) -> Result<HarnessRun> {
    run_suite_inner(suite, None)
}

pub fn run_suite_with_effect_log(
    suite: &super::super::schema::Suite,
    effect_log: &[super::super::schema::EffectLogEntry],
) -> Result<HarnessRun> {
    run_suite_inner(suite, Some(effect_log))
}

pub(super) fn run_suite_inner(
    suite: &super::super::schema::Suite,
    replay_effect_log: Option<&[super::super::schema::EffectLogEntry]>,
) -> Result<HarnessRun> {
    let material = prepare_suite_run(suite)?;
    let trace = collect_trace(suite, replay_effect_log, &material)?;
    let report_value = build_report_value(suite, &material, &trace)?;
    let report_ref = crate::codec::canonical_hash(&report_value)?;
    Ok(HarnessRun {
        report_value,
        report_ref,
        suite_ref: material.suite_ref,
        initial_state_hash: trace.initial_state_hash,
        final_state_hash: trace.final_state_hash,
        status: "pass".to_string(),
    })
}

pub(super) struct SuiteRunMaterial {
    pub(super) suite_ref: String,
    pub(super) policy_gate: preserves::IOValue,
    pub(super) capability_gate: preserves::IOValue,
    pub(super) budget_gate: preserves::IOValue,
    pub(super) policy_ref: String,
    pub(super) capability_ref: String,
    pub(super) budget_ref: String,
    pub(super) budget: super::super::schema::Budget,
}

pub(super) fn prepare_suite_run(suite: &super::super::schema::Suite) -> Result<SuiteRunMaterial> {
    if !suite.actors_explicit {
        return Err(Failure::invalid_harness(
            "missing explicit actor registry fixture; inferred actors cannot execute evidence-bearing suites",
        ));
    }
    validate_actor_registry(suite)?;
    super::super::schema::validate_executor_preflight_inputs(suite)?;
    if !suite.capabilities_explicit {
        return Err(Failure::invalid_harness(
            "missing explicit capability fixture; implicit authority cannot execute evidence-bearing suites",
        ));
    }
    if !suite.budget_explicit {
        return Err(Failure::invalid_harness(
            "missing explicit budget fixture; default resource policy cannot execute evidence-bearing suites",
        ));
    }
    let budget = suite.budget.clone();
    if suite.steps.len() as u64 > budget.max_steps {
        return Err(divergence(
            "resource",
            None,
            budget.max_steps.to_string(),
            suite.steps.len().to_string(),
            "suite step count exceeds budget",
        ));
    }
    Ok(SuiteRunMaterial {
        suite_ref: super::super::schema::suite_ref(suite)?,
        policy_gate: super::super::schema::policy_gate_value(&suite.policy)?,
        capability_gate: super::super::schema::capability_gate_value(&suite.capabilities)?,
        budget_gate: super::super::schema::budget_gate_value(&suite.budget)?,
        policy_ref: crate::codec::canonical_hash(&super::super::schema::policy_value(&suite.policy)?)?,
        capability_ref: crate::codec::canonical_hash(&super::super::schema::capabilities_value(&suite.capabilities)?)?,
        budget_ref: crate::codec::canonical_hash(&super::super::schema::budget_limits_value(&suite.budget))?,
        budget,
    })
}

pub(super) struct RunTrace {
    pub(super) initial_state_hash: String,
    pub(super) final_state_hash: String,
    pub(super) observations: Vec<preserves::IOValue>,
    pub(super) effect_log: Vec<super::super::schema::EffectLogEntry>,
    pub(super) total_events: u64,
}

pub(super) fn collect_trace(
    suite: &super::super::schema::Suite,
    replay_effect_log: Option<&[super::super::schema::EffectLogEntry]>,
    material: &SuiteRunMaterial,
) -> Result<RunTrace> {
    let mut state = super::super::core::RuntimeState::new(suite.seed);
    let initial_state_hash = crate::codec::canonical_hash(&super::super::schema::snapshot_value(&state.snapshot())?)?;
    let mut observations = Vec::with_capacity(suite.steps.len());
    let mut effect_log = Vec::new();
    let mut total_events = 0u64;
    let mut replay_effect_index = 0usize;

    for (index, step) in suite.steps.iter().enumerate() {
        let outcome = run_step(StepRunInput {
            state: &mut state,
            suite,
            step,
            material,
            step_index: index as u64,
            replay_effect_log,
            replay_effect_index: &mut replay_effect_index,
        })?;
        total_events = total_events.saturating_add(outcome.events.len() as u64);
        check_event_budget(
            BudgetCheck {
                step_index: index as u64,
                count: total_events,
            },
            &material.budget,
        )?;
        super::super::schema::append_effect_entries_from_events(&outcome.events, &mut effect_log)?;
        check_effect_budget(
            BudgetCheck {
                step_index: index as u64,
                count: effect_log.len() as u64,
            },
            &material.budget,
        )?;
        observations.push(super::super::schema::observation_value(super::super::schema::ObservationValueInput {
            index: index as u64,
            step_ref: outcome.step_ref,
            before_state_hash: outcome.before_state_hash,
            after_state_hash: outcome.after_state_hash,
            events: outcome.events,
        })?);
    }
    check_replay_consumed(replay_effect_log, replay_effect_index)?;
    Ok(RunTrace {
        initial_state_hash,
        final_state_hash: crate::codec::canonical_hash(&super::super::schema::snapshot_value(&state.snapshot())?)?,
        observations,
        effect_log,
        total_events,
    })
}

pub(super) struct StepRunInput<'a> {
    pub(super) state: &'a mut super::super::core::RuntimeState,
    pub(super) suite: &'a super::super::schema::Suite,
    pub(super) step: &'a super::super::core::CoreStep,
    pub(super) material: &'a SuiteRunMaterial,
    pub(super) step_index: u64,
    pub(super) replay_effect_log: Option<&'a [super::super::schema::EffectLogEntry]>,
    pub(super) replay_effect_index: &'a mut usize,
}

pub(super) struct StepOutcome {
    pub(super) step_ref: String,
    pub(super) before_state_hash: String,
    pub(super) after_state_hash: String,
    pub(super) events: Vec<preserves::IOValue>,
}

pub(super) fn run_step(input: StepRunInput<'_>) -> Result<StepOutcome> {
    let before_state_hash =
        crate::codec::canonical_hash(&super::super::schema::snapshot_value(&input.state.snapshot())?)?;
    let step_ref = crate::codec::canonical_hash(&super::super::schema::step_value(input.step)?)?;
    let admission = admission_step(input.suite, input.step, input.material, input.step_index, &step_ref)?;
    let execution = actor_execution_events(ActorExecutionInput {
        suite: input.suite,
        step: input.step,
        step_index: input.step_index,
        step_ref: &step_ref,
        actor_input: &admission.actor_input,
        hostcall_request: &admission.hostcall_request,
        hostcall_decision: &admission.hostcall_decision,
        admission_decision: &admission.decision,
    })?;
    let runtime_events = runtime_events_for_step(RuntimeStepInput {
        state: input.state,
        step: input.step,
        admission_decision: &admission.decision,
        step_index: input.step_index,
        replay_effect_log: input.replay_effect_log,
        replay_effect_index: input.replay_effect_index,
    })?;
    let boundary_runtime_events = boundary_events(execution, runtime_events);
    let mut events = admission.events;
    events.extend(boundary_runtime_events.clone());
    events.push(super::super::schema::actor_output_value(
        input.step,
        admission.context,
        &admission.decision,
        &boundary_runtime_events,
    )?);
    let after_state_hash =
        crate::codec::canonical_hash(&super::super::schema::snapshot_value(&input.state.snapshot())?)?;
    events.push(turn_journal_value(TurnJournalInput {
        index: input.step_index,
        step_ref: &step_ref,
        before_state_hash: &before_state_hash,
        after_state_hash: &after_state_hash,
        policy_ref: &input.material.policy_ref,
        capability_ref: &input.material.capability_ref,
        budget_ref: &input.material.budget_ref,
        events: &events,
    })?);
    Ok(StepOutcome {
        step_ref,
        before_state_hash,
        after_state_hash,
        events,
    })
}

pub(super) struct AdmissionStep<'a> {
    pub(super) decision: crate::engine::GateDecision,
    pub(super) context: super::super::schema::HostcallEvidenceContext<'a>,
    pub(super) actor_input: preserves::IOValue,
    pub(super) hostcall_request: preserves::IOValue,
    pub(super) hostcall_decision: preserves::IOValue,
    pub(super) events: Vec<preserves::IOValue>,
}

pub(super) fn admission_step<'a>(
    suite: &'a super::super::schema::Suite,
    step: &'a super::super::core::CoreStep,
    material: &'a SuiteRunMaterial,
    step_index: u64,
    step_ref: &'a str,
) -> Result<AdmissionStep<'a>> {
    let request = super::super::core::GateRequest::from_step(step);
    let authority = super::super::schema::admission_authority_evidence(&suite.capabilities, &request)?;
    let decision = suite.policy.decide_with_capabilities(&suite.capabilities, &request);
    let event = super::super::schema::admission_decision_event_value_with_authority(&request, &authority, &decision)?;
    let context = super::super::schema::HostcallEvidenceContext {
        sequence: step_index,
        suite_ref: &material.suite_ref,
        step_ref,
        policy_ref: &material.policy_ref,
        capability_ref: &material.capability_ref,
        budget_ref: &material.budget_ref,
    };
    let actor_input = super::super::schema::actor_input_value(suite, step, context)?;
    let hostcall_request = super::super::schema::hostcall_request_value(suite, step, context, &decision)?;
    let hostcall_decision = super::super::schema::hostcall_decision_value(context, &event, &authority, &decision)?;
    Ok(AdmissionStep {
        decision,
        context,
        events: vec![
            event,
            actor_input.clone(),
            hostcall_request.clone(),
            hostcall_decision.clone(),
        ],
        actor_input,
        hostcall_request,
        hostcall_decision,
    })
}

pub(super) struct ActorExecutionInput<'a> {
    pub(super) suite: &'a super::super::schema::Suite,
    pub(super) step: &'a super::super::core::CoreStep,
    pub(super) step_index: u64,
    pub(super) step_ref: &'a str,
    pub(super) actor_input: &'a preserves::IOValue,
    pub(super) hostcall_request: &'a preserves::IOValue,
    pub(super) hostcall_decision: &'a preserves::IOValue,
    pub(super) admission_decision: &'a crate::engine::GateDecision,
}

pub(super) struct ActorExecutionEvents {
    pub(super) steel: Option<preserves::IOValue>,
    pub(super) wasm: Option<preserves::IOValue>,
}
