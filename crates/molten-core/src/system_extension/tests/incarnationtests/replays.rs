use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

/// The verdict of one restart-fencing conformance trace.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RestartFencingVerdict {
    timer_issues: Vec<DispatchIssue>,
    completion_issues: Vec<CallbackOutcomeIssue>,
    failure_issues: Vec<LifecycleIssue>,
}

impl RestartFencingVerdict {
    fn accepted_deliveries(&self) -> Vec<&'static str> {
        let mut accepted = Vec::new();
        if self.timer_issues.is_empty() {
            accepted.push("delayed timer");
        }
        if self.completion_issues.is_empty() {
            accepted.push("callback completion");
        }
        if self.failure_issues.is_empty() {
            accepted.push("failure notification");
        }
        accepted
    }
}

fn restart_fencing_trace() -> RestartFencingVerdict {
    let manifest = admitted_manifest();
    let instance_a = running_instance();

    // Runtime-local work created under instance A.
    let timer = timer_event(&instance_a);
    let request = request_event(&instance_a);
    let invocation = plan_callback_dispatch(&manifest, &instance_a, ResourceUsage::default(), &request, 0)
        .expect("request admitted for instance A")
        .invocation
        .expect("request invocation for instance A");
    let completion = CallbackOutcome {
        output_refs: vec![HASH_C.to_string()],
        effects: vec![effect(&instance_a)],
        state_ref: Some(HASH_D.to_string()),
        checkpoint_ref: None,
        health: HealthState::Healthy,
    };

    // Instance A fails and restarts as instance B without a new generation.
    let instance_b = restarted_instance(&instance_a);
    assert_eq!(instance_b.generation, instance_a.generation);
    assert!(instance_b.incarnation > instance_a.incarnation);

    // Every delayed item is delivered after the replacement instance runs.
    let timer_issues = plan_callback_dispatch(&manifest, &instance_b, ResourceUsage::default(), &timer, 1)
        .expect_err("the delayed timer must be rejected");
    let completion_issues =
        validate_callback_outcome(&manifest, instance_b.generation, instance_b.incarnation, &invocation, &completion);
    let failure_issues = plan_lifecycle_transition(
        &instance_b,
        &failure_event(&instance_a),
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("the failure notification must be rejected");

    RestartFencingVerdict {
        timer_issues,
        completion_issues,
        failure_issues,
    }
}

#[test]
fn restart_fencing_trace_rejects_every_delayed_runtime_local_delivery() {
    let verdict = restart_fencing_trace();
    let accepted = verdict.accepted_deliveries();
    assert!(
        accepted.is_empty(),
        "the replacement instance accepted stale runtime-local deliveries: {accepted:?}"
    );
    assert!(verdict.timer_issues.contains(&DispatchIssue::StaleIncarnation { actual: 0, active: 1 }));
    assert!(verdict.completion_issues.contains(&CallbackOutcomeIssue::StaleIncarnation {
        actual: Incarnation::new(0),
        active: Incarnation::new(1)
    }));
    assert!(verdict.failure_issues.contains(&LifecycleIssue::StaleIncarnation { actual: 0, active: 1 }));
}

#[test]
fn restart_entry_advances_the_incarnation_and_preserves_the_generation() {
    let instance_a = running_instance();
    assert_eq!(instance_a.incarnation, Incarnation::new(0));

    let instance_b = restarted_instance(&instance_a);
    assert_eq!(instance_b.generation, instance_a.generation);
    assert_eq!(instance_b.incarnation, instance_a.incarnation.checked_add(1).expect("incarnation increment"));

    let recovering = transition(&instance_b, LifecycleEventKind::BeginDrain);
    assert_eq!(recovering.incarnation, instance_b.incarnation);
}

#[test]
fn durable_work_is_readmitted_under_a_fresh_claim_after_restart() {
    let instance_a = running_instance();
    let instance_b = restarted_instance(&instance_a);
    let durable = WorkPresentation {
        work_ref: HASH_C.to_string(),
        class: WorkClass::Durable,
        generation: instance_a.generation,
        incarnation: instance_a.incarnation,
    };
    let claim = DeliveryClaim {
        claim_ref: HASH_D.to_string(),
        class: WorkClass::Durable,
        generation: instance_b.generation,
        incarnation: instance_b.incarnation,
    };

    let admission = admit_work_delivery(&instance_b, &durable, Some(&claim)).expect("durable readmission");
    assert_eq!(admission.incarnation, instance_b.incarnation);
    assert_eq!(admission.claim_ref.as_deref(), Some(HASH_D));
}

#[test]
fn old_callback_presented_as_durable_work_is_rejected() {
    let instance_a = running_instance();
    let instance_b = restarted_instance(&instance_a);
    let old_callback = WorkPresentation {
        work_ref: HASH_C.to_string(),
        class: WorkClass::RuntimeLocal,
        generation: instance_a.generation,
        incarnation: instance_a.incarnation,
    };
    let claim = DeliveryClaim {
        claim_ref: HASH_D.to_string(),
        class: WorkClass::Durable,
        generation: instance_b.generation,
        incarnation: instance_b.incarnation,
    };

    let issues = admit_work_delivery(&instance_b, &old_callback, Some(&claim))
        .expect_err("runtime-local work must not be readmitted as durable work");
    assert!(issues.contains(&ReadmissionIssue::ClassMismatch {
        presented: WorkClass::RuntimeLocal,
        claimed: WorkClass::Durable,
    }));
}

#[test]
fn durable_work_presented_as_a_live_callback_is_rejected() {
    let instance_a = running_instance();
    let instance_b = restarted_instance(&instance_a);
    let durable = WorkPresentation {
        work_ref: HASH_C.to_string(),
        class: WorkClass::Durable,
        generation: instance_a.generation,
        incarnation: instance_a.incarnation,
    };

    let issues = admit_work_delivery(&instance_b, &durable, None).expect_err("durable work needs a fresh claim");
    assert!(issues.contains(&ReadmissionIssue::MissingClaim));

    let stale_claim = DeliveryClaim {
        claim_ref: HASH_D.to_string(),
        class: WorkClass::Durable,
        generation: instance_b.generation,
        incarnation: instance_a.incarnation,
    };
    let stale_issues = admit_work_delivery(&instance_b, &durable, Some(&stale_claim))
        .expect_err("a claim from the previous incarnation must be rejected");
    assert!(stale_issues.contains(&ReadmissionIssue::StaleIncarnation {
        actual: instance_a.incarnation,
        active: instance_b.incarnation,
    }));
}

#[test]
fn future_incarnation_work_is_rejected() {
    let instance = running_instance();
    let mut future_timer = timer_event(&instance);
    future_timer.incarnation = instance.incarnation.checked_add(1).expect("future incarnation");
    let issues = plan_callback_dispatch(&admitted_manifest(), &instance, ResourceUsage::default(), &future_timer, 0)
        .expect_err("work from a future incarnation must be denied");
    assert!(issues.contains(&DispatchIssue::StaleIncarnation {
        actual: instance.incarnation.checked_add(1).expect("future incarnation").get(),
        active: instance.incarnation.get(),
    }));

    let mut future_failure = failure_event(&instance);
    future_failure.incarnation = instance.incarnation.checked_add(1).expect("future incarnation");
    let lifecycle_issues = plan_lifecycle_transition(
        &instance,
        &future_failure,
        ResourceUsage::default(),
        resources().max_restart_attempts,
    )
    .expect_err("a failure notification from a future incarnation must be denied");
    assert!(lifecycle_issues.contains(&LifecycleIssue::StaleIncarnation {
        actual: instance.incarnation.checked_add(1).expect("future incarnation").get(),
        active: instance.incarnation.get(),
    }));
}
