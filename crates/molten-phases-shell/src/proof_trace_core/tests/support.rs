use super::*;

pub(super) const LIFECYCLE_CHECK: &str = "molten-lifecycle-local-semantics";
pub(super) const PROOF_TRACE_LOGICAL_STEP: u64 = 1;

pub(super) fn state_ref(name: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(format!("state:{name}").as_bytes())
}

pub(super) fn lifecycle_input(
    from_state: crate::phases::State,
    to_state: crate::phases::State,
    action: crate::phases::Action,
) -> crate::phases::TransitionInput {
    crate::phases::TransitionInput {
        entity_kind: crate::phases::EntityKind::Service,
        entity_id: "proof-trace-service".to_owned(),
        from_state,
        to_state,
        action,
        cause: "proof-trace".to_owned(),
        policy_refs: Vec::new(),
        resource_refs: Vec::new(),
        evidence_refs: Vec::new(),
        supervisor_ref: None,
        logical_step: PROOF_TRACE_LOGICAL_STEP,
    }
}

pub(super) struct StepStateRefs {
    pub(super) before_state_ref: String,
    pub(super) after_state_ref: String,
}

pub(super) fn lifecycle_step(states: StepStateRefs, input: crate::phases::TransitionInput) -> Step {
    let transition = crate::phases::transition_record(&input).expect("transition record");
    let receipt = crate::phases::transition_receipt(&input).expect("transition receipt");
    Step {
        before_state_ref: states.before_state_ref,
        transition_ref: transition.transition_ref,
        after_state_ref: states.after_state_ref,
        check_names: vec![LIFECYCLE_CHECK.to_owned()],
        decision: receipt.decision,
        diagnostics: receipt.diagnostics,
        receipt_ref: receipt.receipt_ref,
        receipt: ReceiptEvidence::LifecycleTransition {
            transition_value: molten_preserves_shell::iovalue_from_packed(&transition.value)
                .expect("transition iovalue"),
            receipt_value: molten_preserves_shell::iovalue_from_packed(&receipt.value).expect("receipt iovalue"),
        },
    }
}

pub(super) fn valid_steps() -> Vec<Step> {
    let declared = state_ref("declared");
    let spawning = state_ref("spawning");
    let steps = vec![
        lifecycle_step(
            StepStateRefs {
                before_state_ref: declared,
                after_state_ref: spawning.clone(),
            },
            lifecycle_input(
                crate::phases::State::Declared,
                crate::phases::State::Spawning,
                crate::phases::Action::Spawn,
            ),
        ),
        lifecycle_step(
            StepStateRefs {
                before_state_ref: spawning.clone(),
                after_state_ref: spawning,
            },
            lifecycle_input(crate::phases::State::Spawning, crate::phases::State::Ready, crate::phases::Action::Ready),
        ),
    ];
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].after_state_ref, steps[1].before_state_ref);
    steps
}
