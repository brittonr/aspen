use preserves::ValueImpl;

mod decode;

pub fn validate_admission_evidence(
    suite: &super::super::model::Suite,
    observations: &[super::super::model::observed::Observation],
    capability_gate: &super::super::model::observed::CapabilityGateEvidence,
) -> crate::failures::Result<()> {
    if observations.len() != suite.steps.len() {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "admission evidence observation count {} does not match suite step count {}",
            observations.len(),
            suite.steps.len()
        )));
    }

    for (position, (step, observation)) in suite.steps.iter().zip(observations.iter()).enumerate() {
        if observation.events.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "missing admission decision at observation {position}"
            )));
        }
        if super::super::trace::tape::event_boundary(&observation.events[0])
            != super::super::model::observed::EventBoundary::PolicyDecision
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "missing admission decision at observation {position}; first event is not admission-decision-v1"
            )));
        }
        let mut decision_count = 0usize;
        for event in &observation.events {
            if super::super::trace::tape::event_boundary(event)
                == super::super::model::observed::EventBoundary::PolicyDecision
            {
                decision_count = decision_count.saturating_add(1);
            }
        }
        if decision_count != 1 {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "duplicate admission decision at observation {position}: got {decision_count} decisions"
            )));
        }

        let recorded = parse_admission_decision_event(&observation.events[0])?;
        let expected_request = crate::testbed::nucleus::GateRequest::from_step(step);
        if recorded.request != expected_request {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "admission request mismatch at observation {position}"
            )));
        }
        let expected_authority =
            super::super::grants::proofs::admission_authority_evidence(&suite.capabilities, &expected_request)?;
        let recorded_authority = recorded.authority.as_ref().ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!(
                "missing capability authority evidence at observation {position}"
            ))
        })?;
        if recorded_authority != &expected_authority {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "capability authority mismatch at observation {position}"
            )));
        }
        validate_authority_binding(position, recorded_authority, capability_gate)?;
        let expected_decision = suite.policy.decide_with_capabilities(&suite.capabilities, &expected_request);
        if recorded.decision != expected_decision {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "admission decision mismatch at observation {position}"
            )));
        }
        if !recorded.decision.is_allowed() {
            validate_denied_observation_events(position, &observation.events[1..])?;
        }
    }
    debug_assert_eq!(observations.len(), suite.steps.len());
    debug_assert!(!capability_gate.capability_ref.is_empty());
    Ok(())
}

/// The recorded authority must name the preflight capability and proofset, and every grant, derived
/// grant, and UCAN verification ref it carries must be bound by the capability gate.
fn validate_authority_binding(
    position: usize,
    recorded_authority: &super::super::model::observed::AdmissionAuthorityEvidence,
    capability_gate: &super::super::model::observed::CapabilityGateEvidence,
) -> crate::failures::Result<()> {
    if recorded_authority.capability_ref != capability_gate.capability_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "capability authority preflight ref mismatch at observation {position}"
        )));
    }
    if recorded_authority.proofset_ref != capability_gate.proofset_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "capability authority proofset ref mismatch at observation {position}"
        )));
    }
    let preflight_grant_refs: &[String] = capability_gate.grant_refs.as_slice();
    if let Some(grant_ref) = recorded_authority.grant_ref.as_deref()
        && !preflight_grant_refs.iter().any(|preflight_ref| preflight_ref.as_str() == grant_ref)
    {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "capability grant ref at observation {position} is not bound by authority preflight"
        )));
    }
    for derived_grant_ref in &recorded_authority.derived_grant_refs {
        if !capability_gate.derived_grant_refs.as_slice().iter().any(|gate_ref| gate_ref == derived_grant_ref) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "derived grant ref at observation {position} is not bound by capability gate"
            )));
        }
    }
    for verification_ref in &recorded_authority.ucan_verification_receipt_refs {
        if !capability_gate
            .ucan_verification_receipt_refs
            .as_slice()
            .iter()
            .any(|gate_ref| gate_ref == verification_ref)
        {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "UCAN verification receipt ref at observation {position} is not bound by capability gate"
            )));
        }
    }
    debug_assert_eq!(recorded_authority.capability_ref, capability_gate.capability_ref);
    debug_assert_eq!(recorded_authority.proofset_ref, capability_gate.proofset_ref);
    Ok(())
}

pub fn parse_admission_decision_event(
    value: &preserves::IOValue,
) -> crate::failures::Result<super::super::model::observed::AdmissionDecisionEvent> {
    let admission = value
        .collect_simple_record("admission-decision-v1", None)
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <admission-decision-v1 ...>"))?;
    let arity = admission.fields_iter().count();
    if arity != 3 && arity != 4 {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected <admission-decision-v1 ...> with arity 3 or 4, got {arity}"
        )));
    }
    let schema = super::super::model::fields::required_string(&admission[0], "admission decision schema")?;
    if schema != crate::codec::RUNTIME_ADMISSION_DECISION_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported admission decision schema {schema}; expected {}",
            crate::codec::RUNTIME_ADMISSION_DECISION_SCHEMA
        )));
    }
    let request = parse_admission_request(&admission[1])?;
    let (authority, decision_index) = if arity == 4 {
        (Some(self::decode::parse_admission_authority(&admission[2])?), 3)
    } else {
        (None, 2)
    };
    let decision = self::decode::parse_admission_decision(&admission[decision_index])?;
    debug_assert_eq!(schema, crate::codec::RUNTIME_ADMISSION_DECISION_SCHEMA);
    debug_assert!(arity == 3 || arity == 4);
    Ok(super::super::model::observed::AdmissionDecisionEvent {
        value: value.clone(),
        request,
        authority,
        decision,
    })
}

fn validate_denied_observation_events(position: usize, events: &[preserves::IOValue]) -> crate::failures::Result<()> {
    let mut has_rollback_event = false;
    for event in events {
        match super::super::trace::tape::event_boundary(event) {
            super::super::model::observed::EventBoundary::EffectRequest
            | super::super::model::observed::EventBoundary::EffectResponse => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "denied effect emitted effect request/response at observation {position}"
                )));
            }
            super::super::model::observed::EventBoundary::SteelExecution => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "denied turn emitted Steel execution evidence at observation {position}"
                )));
            }
            super::super::model::observed::EventBoundary::WasmExecution => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "denied turn emitted Wasm execution evidence at observation {position}"
                )));
            }
            super::super::model::observed::EventBoundary::PolicyDecision => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "duplicate admission decision at observation {position}"
                )));
            }
            super::super::model::observed::EventBoundary::ActorInput
            | super::super::model::observed::EventBoundary::HostcallRequest
            | super::super::model::observed::EventBoundary::HostcallDecision
            | super::super::model::observed::EventBoundary::RuntimePredicate
            | super::super::model::observed::EventBoundary::ActorOutput => {}
            super::super::model::observed::EventBoundary::Trace if is_turn_rolled_back(event) => {
                has_rollback_event = true;
            }
            super::super::model::observed::EventBoundary::Trace if is_turn_journal(event) => {}
            super::super::model::observed::EventBoundary::Trace => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "denied turn committed action or non-rollback trace at observation {position}"
                )));
            }
        }
    }
    if !has_rollback_event {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "denied turn missing rollback evidence at observation {position}"
        )));
    }
    debug_assert!(has_rollback_event);
    debug_assert!(!events.is_empty());
    Ok(())
}

fn is_turn_rolled_back(value: &preserves::IOValue) -> bool {
    value.collect_simple_record("turn-rolled-back", Some(2)).is_some()
}

pub(in super::super) fn is_turn_journal(value: &preserves::IOValue) -> bool {
    value.collect_simple_record("turn-journal-v1", None).is_some()
}

pub(in super::super) fn parse_admission_request(
    value: &preserves::Value<preserves::IOValue>,
) -> crate::failures::Result<crate::testbed::nucleus::GateRequest> {
    let request_value = crate::codec::value_to_iovalue(value);
    let request = super::super::model::fields::simple_record(&request_value, "request", 5)?;
    Ok(crate::testbed::nucleus::GateRequest {
        actor: super::super::model::fields::required_string(&request[0], "admission request actor")?,
        action: super::super::vetting::roster::parse_admission_action(&super::super::model::fields::required_string(
            &request[1],
            "admission request action",
        )?)?,
        target: super::super::model::fields::optional_request_string(&request[2], "admission request target")?,
        value: super::super::model::fields::optional_request_runtime_value(&request[3], "admission request value")?,
        upper: super::super::model::fields::optional_request_u64(&request[4], "admission request upper")?,
    })
}
