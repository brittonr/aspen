use super::harness::BoundedPush;
use super::harness::DEFAULT_SYNDICATE_HARNESS_SEED;
use super::harness::SYNDICATE_DECISION_DENY;
use super::harness::SYNDICATE_DECISION_PASS;
use super::harness::SYNDICATE_DIAGNOSTIC_ONLY;
use super::harness::SYNDICATE_REFERENCE_SURFACE;
use super::harness::SYNDICATE_REPLAY_RECORDED;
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
    let mut molten_state = RuntimeState::new(DEFAULT_SYNDICATE_HARNESS_SEED);
    let mut syndicate_state = ReferenceHarness::new();
    let mut molten_events = Vec::new();
    let mut syndicate_events = Vec::new();
    let mut flow_control = Vec::with_capacity(steps.len());

    for step in steps {
        let request = AdmissionRequest::from_step(step);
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
            .map_err(|_| crate::failures::Failure::invalid_harness("syndicate fanout count overflow"))?;
        let flow = flow_control_receipt(step, fanout_usize, budget)?;
        let is_flow_passed = flow.decision == SYNDICATE_DECISION_PASS;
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
    let account_value = crate::codec::record("syndicate-account-observation-v1", vec![
        crate::codec::record("surface", vec![crate::codec::string(SYNDICATE_REFERENCE_SURFACE)]),
        crate::codec::record("syndicate-version", vec![crate::codec::string(::syndicate::syndicate_package_version())]),
        crate::codec::record("step-ref", vec![crate::codec::string(&step_ref)]),
        crate::codec::record("fanout", vec![crate::codec::u64_value(usize_to_u64(fanout, "fanout")?)]),
        crate::codec::record("max-fanout", vec![crate::codec::u64_value(usize_to_u64(
            budget.max_fanout,
            "max fanout",
        )?)]),
    ]);
    let account_observation_ref = crate::codec::canonical_hash(&account_value)?;
    let (decision, diagnostics) = if fanout <= budget.max_fanout {
        (SYNDICATE_DECISION_PASS.to_string(), Vec::new())
    } else {
        (SYNDICATE_DECISION_DENY.to_string(), vec!["syndicate-account-fanout-budget-exceeded".to_string()])
    };
    let value = crate::codec::record("syndicate-flow-control-receipt-v1", vec![
        crate::codec::record("step-ref", vec![crate::codec::string(&step_ref)]),
        crate::codec::record("account-observation-ref", vec![crate::codec::string(&account_observation_ref)]),
        crate::codec::record("fanout", vec![crate::codec::u64_value(usize_to_u64(fanout, "fanout")?)]),
        crate::codec::record("max-fanout", vec![crate::codec::u64_value(usize_to_u64(
            budget.max_fanout,
            "max fanout",
        )?)]),
        crate::codec::record("decision", vec![crate::codec::string(&decision)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            diagnostics.iter().map(crate::codec::string).collect(),
        )]),
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value)?;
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
        SYNDICATE_DECISION_PASS.to_string()
    } else {
        SYNDICATE_DECISION_DENY.to_string()
    };
    let value = crate::codec::record("syndicate-parity-receipt-v1", vec![
        crate::codec::record("surface", vec![crate::codec::string(SYNDICATE_REFERENCE_SURFACE)]),
        crate::codec::record("syndicate-version", vec![crate::codec::string(::syndicate::syndicate_package_version())]),
        crate::codec::record("molten-events", vec![refs_value(&molten_event_refs)]),
        crate::codec::record("syndicate-events", vec![refs_value(&syndicate_event_refs)]),
        crate::codec::record("decision", vec![crate::codec::string(&decision)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            diagnostics.iter().map(crate::codec::string).collect(),
        )]),
    ]);
    let receipt_ref = crate::codec::canonical_hash(&value)?;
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
        (SYNDICATE_DIAGNOSTIC_ONLY.to_string(), vec![
            "syndicate-trace-has-no-committed-action-refs".to_string(),
        ])
    } else {
        (SYNDICATE_REPLAY_RECORDED.to_string(), Vec::new())
    };
    let value = crate::codec::record("syndicate-trace-evidence-v1", vec![
        crate::codec::record("surface", vec![crate::codec::string(SYNDICATE_REFERENCE_SURFACE)]),
        crate::codec::record("syndicate-version", vec![crate::codec::string(::syndicate::syndicate_package_version())]),
        crate::codec::record("event-refs", vec![refs_value(&event_refs)]),
        crate::codec::record("replayability", vec![crate::codec::string(&replayability_status)]),
        crate::codec::record("diagnostics", vec![crate::codec::sequence(
            diagnostics.iter().map(crate::codec::string).collect(),
        )]),
    ]);
    let trace_ref = crate::codec::canonical_hash(&value)?;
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
    crate::codec::sequence(refs.iter().map(crate::codec::string).collect())
}

fn usize_to_u64(value: usize, label: &str) -> Result<u64> {
    u64::try_from(value)
        .map_err(|error| MoltenError::invalid_harness(format!("{label} cannot convert from usize to u64: {error}")))
}
