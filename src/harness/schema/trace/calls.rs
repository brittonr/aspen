use preserves::ValueImpl;

pub fn actor_input_value(
    suite: &super::super::model::Suite,
    step: &crate::testbed::nucleus::CoreStep,
    context: super::super::model::observed::HostcallEvidenceContext<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    let actor = step.primary_actor();
    let kind = super::super::model::intake::actor_kind_for_primary_actor(suite, actor)?;
    Ok(crate::codec::record("actor-input-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_ACTOR_INPUT_SCHEMA),
        crate::codec::record("actor", vec![crate::codec::string(actor), crate::codec::string(kind.as_str())]),
        crate::codec::record("sequence", vec![crate::codec::u64_value(context.sequence)]),
        crate::codec::record("step-ref", vec![crate::codec::string(context.step_ref)]),
        crate::codec::record("policy-ref", vec![crate::codec::string(context.policy_ref)]),
        crate::codec::record("capability-ref", vec![crate::codec::string(context.capability_ref)]),
        crate::codec::record("budget-ref", vec![crate::codec::string(context.budget_ref)]),
        crate::codec::record("input", vec![super::super::trace::events::step_value(step)?]),
        hostcall_checks_value(&["canonical-preserves", "actor-registry-binding", "executor-boundary"]),
    ]))
}

pub fn hostcall_request_value(
    suite: &super::super::model::Suite,
    step: &crate::testbed::nucleus::CoreStep,
    context: super::super::model::observed::HostcallEvidenceContext<'_>,
    decision: &crate::engine::GateDecision,
) -> crate::failures::Result<preserves::IOValue> {
    let request = crate::testbed::nucleus::GateRequest::from_step(step);
    let effect_refs = super::super::trace::handles::hostcall_effect_refs(suite, step, context, decision.is_allowed())?;
    let checks = if decision.is_allowed() {
        vec![
            "no-ambient-executor-io",
            "policy-capability-budget-context",
            "handler-binding-available",
            "effect-handle-binding",
            "handle-not-authority",
            "effect-manifest-bound",
            "deny-undeclared-effects",
        ]
    } else {
        vec![
            "no-ambient-executor-io",
            "policy-capability-budget-context",
            "handler-binding-available",
            "effect-handle-binding",
            "handle-not-authority",
        ]
    };
    let mut fields = vec![
        crate::codec::string(crate::codec::RUNTIME_HOSTCALL_REQUEST_SCHEMA),
        crate::codec::record("sequence", vec![crate::codec::u64_value(context.sequence)]),
        crate::codec::record("step-ref", vec![crate::codec::string(context.step_ref)]),
        crate::codec::record("operation", vec![crate::codec::string(request.action.as_str())]),
        super::super::trace::events::admission_request_value(&request)?,
        crate::codec::record("policy-ref", vec![crate::codec::string(context.policy_ref)]),
        crate::codec::record("capability-ref", vec![crate::codec::string(context.capability_ref)]),
        crate::codec::record("budget-ref", vec![crate::codec::string(context.budget_ref)]),
        hostcall_checks_value(&checks),
        crate::codec::record("handler-binding-ref", vec![crate::codec::string(&effect_refs.handler_binding_ref)]),
        crate::codec::record("handle-ref", vec![crate::codec::string(&effect_refs.handle_ref)]),
    ];
    if let Some(effect_manifest_ref) = &effect_refs.effect_manifest_ref {
        fields.push(crate::codec::record("effect-manifest-ref", vec![crate::codec::string(effect_manifest_ref)]));
    }
    if let Some(handler_profile_ref) = &effect_refs.handler_profile_ref {
        fields.push(crate::codec::record("handler-profile-ref", vec![crate::codec::string(handler_profile_ref)]));
    }
    if let Some(effect_request_ref) = &effect_refs.effect_request_ref {
        fields.push(crate::codec::record("effect-request-ref", vec![crate::codec::string(effect_request_ref)]));
    }
    if let Some(effect_binding_receipt_ref) = &effect_refs.effect_binding_receipt_ref {
        fields.push(crate::codec::record("effect-binding-receipt-ref", vec![crate::codec::string(
            effect_binding_receipt_ref,
        )]));
    }
    debug_assert!(fields.len() == 11 || fields.len() == 15);
    debug_assert!(!checks.is_empty());
    Ok(crate::codec::record("hostcall-request-v1", fields))
}

pub fn validate_hostcall_effect_binding_request(
    hostcall_request: &preserves::IOValue,
    operation: &str,
) -> crate::failures::Result<()> {
    let request = hostcall_request.collect_simple_record("hostcall-request-v1", Some(15)).ok_or_else(|| {
        crate::failures::Failure::invalid_harness("executor hostcall gate requires bound effect request evidence")
    })?;
    let request_operation = super::super::model::fields::required_record_string(
        &request[3],
        "operation",
        crate::codec::FieldLabel("hostcall request operation"),
    )?;
    if request_operation != operation {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "executor hostcall gate operation mismatch: got {request_operation}, expected {operation}"
        )));
    }
    for (field, label) in [
        (&request[11], "effect-manifest-ref"),
        (&request[12], "handler-profile-ref"),
        (&request[13], "effect-request-ref"),
        (&request[14], "effect-binding-receipt-ref"),
    ] {
        let content_ref =
            super::super::model::fields::required_record_string(field, label, crate::codec::FieldLabel(label))?;
        crate::codec::validate_content_ref(&content_ref)?;
    }
    debug_assert_eq!(request_operation, operation);
    debug_assert_eq!(request.fields_iter().count(), 15);
    Ok(())
}

pub fn hostcall_decision_value(
    context: super::super::model::observed::HostcallEvidenceContext<'_>,
    admission_event: &preserves::IOValue,
    authority: &super::super::model::observed::AdmissionAuthorityEvidence,
    decision: &crate::engine::GateDecision,
) -> crate::failures::Result<preserves::IOValue> {
    let authority_value = super::super::trace::events::admission_authority_value(authority);
    debug_assert!(!context.step_ref.is_empty());
    debug_assert!(!decision.status().is_empty());
    Ok(crate::codec::record("hostcall-decision-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_HOSTCALL_DECISION_SCHEMA),
        crate::codec::record("sequence", vec![crate::codec::u64_value(context.sequence)]),
        crate::codec::record("step-ref", vec![crate::codec::string(context.step_ref)]),
        crate::codec::record("decision", vec![
            crate::codec::string(decision.status()),
            crate::codec::string(decision.reason()),
        ]),
        crate::codec::record("admission-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            admission_event,
        )?)]),
        crate::codec::record("authority-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &authority_value,
        )?)]),
        crate::codec::record("policy-ref", vec![crate::codec::string(context.policy_ref)]),
        crate::codec::record("capability-ref", vec![crate::codec::string(context.capability_ref)]),
        crate::codec::record("budget-ref", vec![crate::codec::string(context.budget_ref)]),
        hostcall_checks_value(&["admission-binding", "authority-binding", "budget-binding"]),
    ]))
}

pub fn actor_output_value(
    step: &crate::testbed::nucleus::CoreStep,
    context: super::super::model::observed::HostcallEvidenceContext<'_>,
    decision: &crate::engine::GateDecision,
    runtime_events: &[preserves::IOValue],
) -> crate::failures::Result<preserves::IOValue> {
    let runtime_events_value = crate::codec::sequence(runtime_events.to_vec());
    Ok(crate::codec::record("actor-output-v1", vec![
        crate::codec::string(crate::codec::RUNTIME_ACTOR_OUTPUT_SCHEMA),
        crate::codec::record("actor", vec![crate::codec::string(step.primary_actor())]),
        crate::codec::record("sequence", vec![crate::codec::u64_value(context.sequence)]),
        crate::codec::record("step-ref", vec![crate::codec::string(context.step_ref)]),
        crate::codec::record("decision", vec![crate::codec::string(decision.status())]),
        crate::codec::record("events-ref", vec![crate::codec::string(crate::codec::canonical_hash(
            &runtime_events_value,
        )?)]),
        crate::codec::record("events", vec![crate::codec::u64_value(runtime_events.len() as u64)]),
        hostcall_checks_value(&["staged-output", "deterministic-trace"]),
    ]))
}

pub(in super::super) fn hostcall_checks_value(checks: &[&str]) -> preserves::IOValue {
    crate::codec::record("checks", vec![crate::codec::sequence(
        checks
            .iter()
            .map(|name| crate::codec::record("check", vec![crate::codec::string(*name), crate::codec::string("pass")]))
            .collect(),
    )])
}
