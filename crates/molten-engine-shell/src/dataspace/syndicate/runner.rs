use super::spec::BoundedPush;
use super::*;

// r[impl molten.syndicate_dataspace.reference_harness]
// r[impl molten.syndicate_dataspace.parity_receipts]
// r[impl molten.syndicate_dataspace.cap_attenuation]
// r[impl molten.syndicate_dataspace.flow_control_receipts]
// r[impl molten.syndicate_dataspace.trace_evidence]
pub fn run_reference_harness(
    steps: &[Step],
    capabilities: &CapabilityContext,
    budget: ResourceBudget,
) -> Result<ReferenceRun> {
    let mut molten_state = super::super::RuntimeState::new(super::spec::DEFAULT_SYNDICATE_HARNESS_SEED);
    let mut syndicate_state = ReferenceHarness::new();
    let mut molten_events = Vec::new();
    let mut syndicate_events = Vec::new();
    let mut flow_control = Vec::with_capacity(steps.len());

    for step in steps {
        let request = GateRequest::from_step(step);
        let authorization = capabilities.authorize(&request);
        if !authorization.authorized {
            let rollback =
                denied_event(step, "missing Molten capability admission; Syndicate cap evidence is diagnostic-only");
            molten_events.push_bounded(rollback.clone())?;
            syndicate_events.push_bounded(rollback)?;
            continue;
        }

        let fanout = syndicate_state.preview_fanout(step)?;
        let fanout_usize = usize::try_from(fanout)
            .map_err(|_| molten_node_host::error::Failure::invalid_harness("syndicate fanout count overflow"))?;
        let flow = flow_control_receipt(step, fanout_usize, budget)?;
        let is_flow_passed = flow.decision == super::spec::SYNDICATE_DECISION_PASS;
        flow_control.push(flow);
        if !is_flow_passed {
            let rollback = denied_event(step, "Syndicate account fanout exceeds Molten resource budget");
            molten_events.push_bounded(rollback.clone())?;
            syndicate_events.push_bounded(rollback)?;
            continue;
        }

        let molten_new = molten_state.apply_step(step);
        for event in molten_new {
            molten_events.push_bounded(event)?;
        }
        let syndicate_new = syndicate_state.apply_step(step)?;
        for event in syndicate_new {
            syndicate_events.push_bounded(event)?;
        }
    }

    let parity = parity_receipt(&molten_events, &syndicate_events)?;
    let trace = trace_evidence(&syndicate_events)?;
    debug_assert!(flow_control.len() <= steps.len());
    debug_assert!(!parity.receipt_ref.is_empty());
    Ok(ReferenceRun {
        molten_events,
        syndicate_events,
        parity,
        trace,
        flow_control,
    })
}

fn denied_event(step: &Step, reason: &str) -> Event {
    Event::TurnRolledBack {
        actor: step.primary_actor().to_string(),
        reason: reason.to_string(),
    }
}

fn flow_control_receipt(step: &Step, fanout: usize, budget: ResourceBudget) -> Result<FlowControlReceipt> {
    let step_ref = step.step_ref();
    let account_value = molten_preserves_shell::record("syndicate-account-observation-v1", vec![
        molten_preserves_shell::record("surface", vec![molten_preserves_shell::string(
            super::spec::SYNDICATE_REFERENCE_SURFACE,
        )]),
        molten_preserves_shell::record("syndicate-version", vec![molten_preserves_shell::string(
            ::syndicate::syndicate_package_version(),
        )]),
        molten_preserves_shell::record("step-ref", vec![molten_preserves_shell::string(&step_ref)]),
        molten_preserves_shell::record("fanout", vec![molten_preserves_shell::u64_value(usize_to_u64(
            fanout, "fanout",
        )?)]),
        molten_preserves_shell::record("max-fanout", vec![molten_preserves_shell::u64_value(usize_to_u64(
            budget.max_fanout,
            "max fanout",
        )?)]),
    ]);
    let account_observation_ref = molten_preserves_shell::canonical_hash(&account_value)?;
    let (decision, diagnostics) = if fanout <= budget.max_fanout {
        (super::spec::SYNDICATE_DECISION_PASS.to_string(), Vec::new())
    } else {
        (super::spec::SYNDICATE_DECISION_DENY.to_string(), vec![
            "syndicate-account-fanout-budget-exceeded".to_string(),
        ])
    };
    let value = molten_preserves_shell::record("syndicate-flow-control-receipt-v1", vec![
        molten_preserves_shell::record("step-ref", vec![molten_preserves_shell::string(&step_ref)]),
        molten_preserves_shell::record("account-observation-ref", vec![molten_preserves_shell::string(
            &account_observation_ref,
        )]),
        molten_preserves_shell::record("fanout", vec![molten_preserves_shell::u64_value(usize_to_u64(
            fanout, "fanout",
        )?)]),
        molten_preserves_shell::record("max-fanout", vec![molten_preserves_shell::u64_value(usize_to_u64(
            budget.max_fanout,
            "max fanout",
        )?)]),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(&decision)]),
        molten_preserves_shell::record("diagnostics", vec![molten_preserves_shell::sequence(
            diagnostics.iter().map(molten_preserves_shell::string).collect(),
        )]),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert!(!account_observation_ref.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(FlowControlReceipt {
        decision,
        step_ref,
        fanout,
        max_fanout: budget.max_fanout,
        account_observation_ref,
        diagnostics,
        receipt_ref,
        value,
    })
}

fn parity_receipt(molten_events: &[Event], syndicate_events: &[Event]) -> Result<ParityReceipt> {
    // The parity compares the semantic actions. The committed turn record is
    // Molten's causal annotation, and the reference surface has no counterpart.
    let semantic_events: Vec<Event> = molten_events
        .iter()
        .filter(|event| !matches!(event, Event::TurnCommitted { .. }))
        .cloned()
        .collect();
    let molten_event_refs = event_refs(&semantic_events);
    let syndicate_event_refs = event_refs(syndicate_events);
    let diagnostics = parity_diagnostics(&molten_event_refs, &syndicate_event_refs)?;
    let decision = if diagnostics.is_empty() {
        super::spec::SYNDICATE_DECISION_PASS.to_string()
    } else {
        super::spec::SYNDICATE_DECISION_DENY.to_string()
    };
    let value = molten_preserves_shell::record("syndicate-parity-receipt-v1", vec![
        molten_preserves_shell::record("surface", vec![molten_preserves_shell::string(
            super::spec::SYNDICATE_REFERENCE_SURFACE,
        )]),
        molten_preserves_shell::record("syndicate-version", vec![molten_preserves_shell::string(
            ::syndicate::syndicate_package_version(),
        )]),
        molten_preserves_shell::record("molten-events", vec![refs_value(&molten_event_refs)]),
        molten_preserves_shell::record("syndicate-events", vec![refs_value(&syndicate_event_refs)]),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(&decision)]),
        molten_preserves_shell::record("diagnostics", vec![molten_preserves_shell::sequence(
            diagnostics.iter().map(molten_preserves_shell::string).collect(),
        )]),
    ]);
    let receipt_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(molten_event_refs.len(), semantic_events.len());
    debug_assert!(!receipt_ref.is_empty());
    Ok(ParityReceipt {
        decision,
        molten_event_refs,
        syndicate_event_refs,
        diagnostics,
        receipt_ref,
        value,
    })
}

fn trace_evidence(events: &[Event]) -> Result<TraceEvidence> {
    let event_refs = event_refs(events);
    let (replayability_status, diagnostics) = if event_refs.is_empty() {
        (super::spec::SYNDICATE_DIAGNOSTIC_ONLY.to_string(), vec![
            "syndicate-trace-has-no-committed-action-refs".to_string(),
        ])
    } else {
        (super::spec::SYNDICATE_REPLAY_RECORDED.to_string(), Vec::new())
    };
    let value = molten_preserves_shell::record("syndicate-trace-evidence-v1", vec![
        molten_preserves_shell::record("surface", vec![molten_preserves_shell::string(
            super::spec::SYNDICATE_REFERENCE_SURFACE,
        )]),
        molten_preserves_shell::record("syndicate-version", vec![molten_preserves_shell::string(
            ::syndicate::syndicate_package_version(),
        )]),
        molten_preserves_shell::record("event-refs", vec![refs_value(&event_refs)]),
        molten_preserves_shell::record("replayability", vec![molten_preserves_shell::string(&replayability_status)]),
        molten_preserves_shell::record("diagnostics", vec![molten_preserves_shell::sequence(
            diagnostics.iter().map(molten_preserves_shell::string).collect(),
        )]),
    ]);
    let trace_ref = molten_preserves_shell::canonical_hash(&value)?;
    debug_assert_eq!(event_refs.len(), events.len());
    debug_assert!(!trace_ref.is_empty());
    Ok(TraceEvidence {
        replayability_status,
        event_refs,
        diagnostics,
        trace_ref,
        value,
    })
}

fn event_refs(events: &[Event]) -> Vec<String> {
    events.iter().map(Event::event_ref).collect()
}

fn parity_diagnostics(left: &[String], right: &[String]) -> Result<Vec<String>> {
    if left == right {
        return Ok(Vec::new());
    }
    let mut diagnostics = Vec::new();
    let shared = left.len().min(right.len());
    for index in usize::default()..shared {
        if left[index] != right[index] {
            diagnostics.push_bounded(format!("first-divergent-event-ref-index-{index}"))?;
            return Ok(diagnostics);
        }
    }
    diagnostics.push_bounded("event-ref-count-mismatch".to_string())?;
    Ok(diagnostics)
}

fn refs_value(refs: &[String]) -> IoValue {
    molten_preserves_shell::sequence(refs.iter().map(molten_preserves_shell::string).collect())
}

fn usize_to_u64(value: usize, label: &str) -> Result<u64> {
    u64::try_from(value)
        .map_err(|error| Failure::invalid_harness(format!("{label} cannot convert from usize to u64: {error}")))
}
