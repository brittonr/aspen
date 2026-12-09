//! Every supervision run keeps the record refs, counts, replay, gate and summary the shell
//! produced before the extraction.

use super::goldens::*;
use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn check_run(label: &str, suite_value: &PackedValue) {
    check_ref(&format!("{label}.suite"), suite_value);
    let run = run_service_supervision_suite_value(suite_value).expect("run");
    check(&format!("{label}.report"), &run.report_ref);
    let groups: [(&str, &Vec<PackedValue>); 9] = [
        ("failure", &run.failure_markers),
        ("status", &run.statuses),
        ("lifecycle", &run.lifecycle_receipts),
        ("notification", &run.monitor_notifications),
        ("restart", &run.restart_decisions),
        ("demand", &run.scheduled_demands),
        ("cleanup", &run.cleanup_receipts),
        ("retraction", &run.retractions),
        ("retention", &run.retention_inputs),
    ];
    for (name, values) in groups {
        check(&format!("{label}.{name}.count"), &values.len().to_string());
        for (index, value) in values.iter().enumerate() {
            check_ref(&format!("{label}.{name}[{index}]"), value);
        }
    }
    let replay = replay_service_supervision_report(&run.value).expect("replay");
    let replayed = format!("{} {} {}", replay.expected_report_ref, replay.actual_report_ref, replay.decision);
    check(&format!("{label}.replay"), &replayed);
    check_gate(label, &run.value);
    check(&format!("{label}.summary"), &service_supervision_summary(&run.value).expect("summary"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn fixture_records_keep_the_shell_refs() {
    let parsed = fixture_suite();
    check_ref("fixture.owned_state", &parsed.owned_state.value);
    check_ref("fixture.manifest", &parsed.manifest.value);
    check_ref("fixture.restart_policy", &parsed.restart_policy.value);
    check_ref("fixture.link[0]", &parsed.links[0].value);
    check_ref("fixture.monitor[0]", &parsed.monitors[0].value);
    check_ref("fixture.monitor[1]", &parsed.monitors[1].value);
    check("fixture.owned_state.ref", &parsed.owned_state.state_ref);
    check_ref("foreign.owned_state", &foreign_owned_state());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn restart_pass_budget_and_backoff_runs_keep_the_shell_refs() {
    check_run("pass", &supervision_fixture_suite_value().expect("fixture"));
    for attempt in 1..=3 {
        check_run(&format!("attempt{attempt}"), &suite_with_attempt(attempt));
    }
    check_run("backoff", &backoff_suite());
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn revocation_foreign_resource_and_authority_runs_keep_the_shell_refs() {
    let mut revoked = fixture_suite();
    revoked.evidence.revocation_refs = vec![test_ref("revocation")];
    let owned = revoked.owned_state.value.clone();
    check_run("revocation", &rebuild(revoked, owned, 0, 0));
    check_run("foreign", &rebuild(fixture_suite(), foreign_owned_state(), 2, 0));
    let mut resource = fixture_suite();
    resource.evidence.resource_refs.clear();
    let owned = resource.owned_state.value.clone();
    check_run("resource", &rebuild(resource, owned, 0, 0));
    let mut authority = fixture_suite();
    authority.evidence.authority_refs.clear();
    let owned = authority.owned_state.value.clone();
    check_run("authority", &rebuild(authority, owned, 0, 0));
}

/// The fixture with a three-step backoff, at attempt 1 and logical step 2.
fn backoff_suite() -> PackedValue {
    let refs = sample::FixtureRefs::new();
    let policy = sample::fixture_restart_policy(&refs, 3).expect("policy");
    let manifest = sample::fixture_manifest(&refs, canonical_hash(&policy)).expect("manifest");
    let owned = sample::fixture_owned_state(canonical_hash(&manifest)).expect("owned");
    service_supervision_suite_value(&ServiceSupervisionSuiteInput {
        manifest,
        links: vec![sample::fixture_link(&refs.policy_ref).expect("link")],
        monitors: sample::fixture_monitors(&refs.policy_ref).expect("monitors"),
        restart_policy: policy,
        owned_state: owned,
        restart_attempt: 1,
        logical_step: 2,
        evidence: fixture_suite().evidence,
    })
    .expect("backoff suite")
}
