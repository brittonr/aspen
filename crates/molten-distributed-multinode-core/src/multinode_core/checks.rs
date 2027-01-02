use super::*;

pub(super) fn scenario_fixture_diagnostics(
    fixture: &ScenarioFixture,
    execution_profiles: &[crate::distributed_core::CiProfile],
    topology_profiles: &[TopologyProfile],
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    collect_required_text_diagnostic(field("scenario-id"), &fixture.scenario_id, &mut diagnostics)?;
    collect_required_text_diagnostic(field("purpose"), &fixture.purpose, &mut diagnostics)?;
    collect_required_text_diagnostic(field("evidence-scope"), &fixture.evidence_scope, &mut diagnostics)?;
    collect_required_text_diagnostic(field("topology-profile"), &fixture.topology_profile_id, &mut diagnostics)?;
    collect_required_text_diagnostic(field("execution-profile"), &fixture.execution_profile_id, &mut diagnostics)?;
    collect_required_text_diagnostic(field("command-surface"), &fixture.command_surface, &mut diagnostics)?;
    collect_required_text_diagnostic(field("unavailable-policy"), &fixture.unavailable_policy, &mut diagnostics)?;
    push_if(&mut diagnostics, fixture.expected_artifact_kinds.is_empty(), "fixture-missing-artifact-kind")?;
    push_if(&mut diagnostics, fixture.receipt_refs.is_empty(), "fixture-missing-receipt-ref")?;
    push_if(&mut diagnostics, fixture.variance_refs.is_empty(), "fixture-missing-variance-ref")?;
    push_if(&mut diagnostics, fixture.diagnostic_log_refs.is_empty(), "fixture-missing-diagnostic-log-ref")?;
    push_if(&mut diagnostics, fixture.caveats.is_empty(), "fixture-missing-evidence-caveat")?;
    if fixture.unsupported_claims_pass {
        push_diagnostic(&mut diagnostics, "fixture-unsupported-pass-claim".to_string())?;
    }
    collect_invalid_ref_diagnostics(
        "scenario fixture",
        &[
            fixture.topology_ref.clone(),
            fixture.seed_ref.clone(),
            fixture.fault_plan_ref.clone(),
        ],
        &mut diagnostics,
    )?;
    collect_invalid_ref_diagnostics("scenario receipt", &fixture.receipt_refs, &mut diagnostics)?;
    collect_invalid_ref_diagnostics("scenario variance", &fixture.variance_refs, &mut diagnostics)?;
    collect_invalid_ref_diagnostics("scenario diagnostic log", &fixture.diagnostic_log_refs, &mut diagnostics)?;
    match execution_profiles.iter().find(|profile| profile.id == fixture.execution_profile_id) {
        Some(profile) => {
            if fixture.command_surface != profile.command {
                push_diagnostic(&mut diagnostics, "fixture-command-profile-mismatch".to_string())?;
            }
            if fixture.expected_artifact_kinds != profile.expected_artifact_kinds {
                push_diagnostic(&mut diagnostics, "fixture-artifact-kind-mismatch".to_string())?;
            }
        }
        None => push_diagnostic(&mut diagnostics, "fixture-execution-profile-missing".to_string())?,
    }
    if !topology_profiles.iter().any(|profile| profile.id == fixture.topology_profile_id) {
        push_diagnostic(&mut diagnostics, "fixture-topology-profile-missing".to_string())?;
    }
    debug_assert!(!execution_profiles.is_empty() || !diagnostics.is_empty());
    debug_assert!(!topology_profiles.is_empty() || !diagnostics.is_empty());
    Ok(diagnostics)
}

pub(super) fn control_quorum_profile() -> TopologyProfile {
    TopologyProfile {
        id: PROFILE_CONTROL_QUORUM.to_string(),
        roles: vec![
            role(RoleSpec {
                node_id: "node-a",
                role: ROLE_VOTER,
                membership: MEMBERSHIP_VOTER,
            }),
            role(RoleSpec {
                node_id: "node-b",
                role: ROLE_VOTER,
                membership: MEMBERSHIP_VOTER,
            }),
            role(RoleSpec {
                node_id: "node-c",
                role: ROLE_VOTER,
                membership: MEMBERSHIP_VOTER,
            }),
        ],
        allowed_links: vec![
            link(LinkSpec {
                from: "node-a",
                to: "node-b",
                topic: "raft-control",
            }),
            link(LinkSpec {
                from: "node-b",
                to: "node-c",
                topic: "raft-control",
            }),
            link(LinkSpec {
                from: "node-c",
                to: "node-a",
                topic: "raft-control",
            }),
        ],
        evidence_scope: "replicated control-plane quorum evidence".to_string(),
        required_receipt_kinds: vec!["quorum".to_string(), "dispatch".to_string(), "ledger".to_string()],
        caveats: vec!["quorum evidence is scoped to declared voters".to_string()],
    }
}

pub(super) fn restart_rejoin_profile() -> TopologyProfile {
    TopologyProfile {
        id: PROFILE_RESTART_REJOIN.to_string(),
        roles: vec![
            role(RoleSpec {
                node_id: "stable",
                role: ROLE_VOTER,
                membership: MEMBERSHIP_VOTER,
            }),
            role(RoleSpec {
                node_id: "restarting",
                role: ROLE_RESTARTING_MEMBER,
                membership: MEMBERSHIP_VOTER,
            }),
        ],
        allowed_links: vec![link(LinkSpec {
            from: "stable",
            to: "restarting",
            topic: "restart-rejoin",
        })],
        evidence_scope: "state-root restart and rejoin evidence".to_string(),
        required_receipt_kinds: vec!["startup".to_string(), "shutdown".to_string(), "rejoin".to_string()],
        caveats: vec!["restart evidence does not imply WAN durability".to_string()],
    }
}

pub(super) fn build_local_multiprocess_executable_run_inner(
    input: &LocalMultiprocessExecutableRunInput,
) -> Result<LocalMultiprocessExecutableRunReceipt> {
    let plan = build_local_multiprocess_plan(&input.plan)?;
    let mut diagnostics = input.diagnostics.clone();
    if plan.decision != PASS_DECISION {
        push_diagnostic(&mut diagnostics, "local-executable-plan-denied".to_string())?;
        for diagnostic in &plan.diagnostics {
            push_diagnostic(&mut diagnostics, format!("plan:{diagnostic}"))?;
        }
    }
    collect_required_text_diagnostic(field("local-executable-ticket-status"), &input.ticket_status, &mut diagnostics)?;
    if input.ticket_status != TICKET_STATUS_CURRENT {
        push_diagnostic(&mut diagnostics, "local-executable-stale-ticket".to_string())?;
    }
    if input.child_timed_out {
        push_diagnostic(&mut diagnostics, "local-executable-child-timeout".to_string())?;
    }
    for orphaned_process in &input.orphaned_processes {
        collect_required_text_diagnostic(
            field("local-executable-orphaned-process"),
            orphaned_process,
            &mut diagnostics,
        )?;
        push_diagnostic(&mut diagnostics, format!("local-executable-orphaned-process:{orphaned_process}"))?;
    }
    if !input.cleanup_succeeded {
        push_diagnostic(&mut diagnostics, "local-executable-cleanup-failed".to_string())?;
    }
    let run = build_local_multiprocess_run_receipt(&LocalMultiprocessRunInput {
        plan_ref: plan.plan_ref.clone(),
        startup_refs: input.startup_refs.clone(),
        workflow_refs: input.workflow_refs.clone(),
        shutdown_refs: input.shutdown_refs.clone(),
        cleanup_refs: input.cleanup_refs.clone(),
        diagnostics,
        caveats: input.caveats.clone(),
    })?;
    let value = local_multiprocess_executable_run_value(&LocalMultiprocessExecutableRunValueInput {
        input,
        plan_ref: &plan.plan_ref,
        run_ref: &run.receipt_ref,
        decision: &run.decision,
        diagnostics: &run.diagnostics,
    })?;
    let executable_ref = canonical_hash(&value)?;
    debug_assert!(!executable_ref.is_empty());
    debug_assert!(!plan.plan_ref.is_empty());
    Ok(LocalMultiprocessExecutableRunReceipt {
        decision: run.decision,
        diagnostics: run.diagnostics,
        plan_ref: plan.plan_ref,
        run_ref: run.receipt_ref,
        executable_ref,
        value,
    })
}

pub(super) fn subscriber_peer_profile() -> TopologyProfile {
    TopologyProfile {
        id: PROFILE_SUBSCRIBER_PEER.to_string(),
        roles: vec![
            role(RoleSpec {
                node_id: "voter",
                role: ROLE_VOTER,
                membership: MEMBERSHIP_VOTER,
            }),
            role(RoleSpec {
                node_id: "subscriber",
                role: ROLE_SUBSCRIBER,
                membership: MEMBERSHIP_SUBSCRIBER,
            }),
        ],
        allowed_links: vec![link(LinkSpec {
            from: "voter",
            to: "subscriber",
            topic: "observation",
        })],
        evidence_scope: "non-voting subscriber observation evidence".to_string(),
        required_receipt_kinds: vec!["observe".to_string(), "membership-denial".to_string()],
        caveats: vec!["subscriber evidence cannot satisfy voter membership".to_string()],
    }
}

pub(super) fn scenario_fixture_value(fixture: &ScenarioFixture) -> Result<IoValue> {
    crate::ensure_count_at_most(
        fixture.expected_artifact_kinds.len(),
        crate::MaxCount(MAX_MULTINODE_ITEMS),
        "fixture artifacts",
    )?;
    crate::ensure_count_at_most(fixture.receipt_refs.len(), crate::MaxCount(MAX_MULTINODE_ITEMS), "fixture receipts")?;
    crate::ensure_count_at_most(fixture.variance_refs.len(), crate::MaxCount(MAX_MULTINODE_ITEMS), "fixture variance")?;
    crate::ensure_count_at_most(
        fixture.diagnostic_log_refs.len(),
        crate::MaxCount(MAX_MULTINODE_ITEMS),
        "fixture logs",
    )?;
    debug_assert!(fixture.receipt_refs.len() <= MAX_MULTINODE_ITEMS);
    debug_assert!(fixture.diagnostic_log_refs.len() <= MAX_MULTINODE_ITEMS);
    Ok(record("multinode-scenario-fixture-v1", vec![
        string(MULTINODE_SCENARIO_FIXTURE_SCHEMA),
        record("id", vec![string(&fixture.scenario_id)]),
        record("purpose", vec![string(&fixture.purpose)]),
        record("evidence-scope", vec![string(&fixture.evidence_scope)]),
        record("topology-profile", vec![string(&fixture.topology_profile_id)]),
        record("execution-profile", vec![string(&fixture.execution_profile_id)]),
        record("command", vec![string(&fixture.command_surface)]),
        record("artifact-kinds", vec![strings_sequence(&fixture.expected_artifact_kinds)]),
        record("topology", vec![string(&fixture.topology_ref)]),
        record("seed", vec![string(&fixture.seed_ref)]),
        record("fault-plan", vec![string(&fixture.fault_plan_ref)]),
        record("receipts", vec![refs_sequence(&fixture.receipt_refs)]),
        record("variance", vec![refs_sequence(&fixture.variance_refs)]),
        record("diagnostic-logs", vec![refs_sequence(&fixture.diagnostic_log_refs)]),
        record("unavailable-policy", vec![string(&fixture.unavailable_policy)]),
        record("unsupported-claims-pass", vec![bool_value(fixture.unsupported_claims_pass)]),
        record("caveats", vec![strings_sequence(&fixture.caveats)]),
        checks_value(&[
            ("fixture-declarative", PASS_DECISION),
            ("ambient-runtime-state-excluded", PASS_DECISION),
            ("logs-diagnostic-only", PASS_DECISION),
        ]),
    ]))
}
