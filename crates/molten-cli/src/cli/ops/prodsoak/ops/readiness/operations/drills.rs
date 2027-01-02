pub(in super::super) fn deployment_profile(
    args: super::super::super::super::def::ops::DeploymentProfileArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let profile_identity = args.profile_identity.unwrap_or_else(|| args.profile_name.clone());
    let value = molten::launch::deployment_profile_value(&molten::launch::DeploymentProfileInput {
        decision: &args.decision,
        profile_name: &args.profile_name,
        schema_id: &args.schema_id,
        schema_version: args.schema_version,
        source_language: &args.source_language,
        profile_identity: &profile_identity,
        profile_ref: &args.profile_ref,
        state_layout_refs: &args.state_layout_refs,
        required_adapter_refs: &args.required_adapter_refs,
        source_gate_refs: &args.source_gate_refs,
        resource_limit_refs: &args.resource_limit_refs,
        redaction_setting_refs: &args.redaction_setting_refs,
        live_transport_refs: &args.live_transport_refs,
        startup_expectation_refs: &args.startup_expectation_refs,
        shutdown_expectation_refs: &args.shutdown_expectation_refs,
        diagnostics: &args.diagnostics,
    })?;
    debug_assert!(value.is_record());
    debug_assert!(!profile_identity.is_empty());
    Ok(super::super::Emission {
        value,
        out: args.out,
        kind: "deployment-profile",
        subject: args.profile_name,
        decision: args.decision,
    })
}

pub(in super::super) fn backup_restore_drill(
    args: super::super::super::super::def::ops::BackupRestoreDrillArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    Ok(super::super::Emission {
        value: molten::launch::backup_restore_drill_value(&molten::launch::BackupRestoreDrillInput {
            decision: &args.decision,
            drill_name: &args.drill_name,
            ledger_refs: &args.ledger_refs,
            redb_refs: &args.redb_refs,
            chunk_refs: &args.chunk_refs,
            identity_refs: &args.identity_refs,
            retention_pin_refs: &args.retention_pin_refs,
            source_gate_refs: &args.source_gate_refs,
            restore_verification_refs: &args.restore_verification_refs,
            tamper_denial_refs: &args.tamper_denial_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "backup-restore-drill",
        subject: args.drill_name,
        decision: args.decision,
    })
}

pub(in super::super) fn upgrade_rollback_drill(
    args: super::super::super::super::def::ops::UpgradeRollbackDrillArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    Ok(super::super::Emission {
        value: molten::launch::upgrade_rollback_drill_value(&molten::launch::UpgradeRollbackDrillInput {
            decision: &args.decision,
            plan_name: &args.plan_name,
            migration_refs: &args.migration_refs,
            smoke_refs: &args.smoke_refs,
            rollback_eligibility_refs: &args.rollback_eligibility_refs,
            irreversible_exclusion_refs: &args.irreversible_exclusion_refs,
            post_rollback_refs: &args.post_rollback_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "upgrade-rollback-drill",
        subject: args.plan_name,
        decision: args.decision,
    })
}

pub(in super::super) fn observability_slo(
    args: super::super::super::super::def::ops::ObservabilitySloArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    Ok(super::super::Emission {
        value: molten::launch::observability_slo_value(&molten::launch::ObservabilitySloInput {
            decision: &args.decision,
            snapshot_name: &args.snapshot_name,
            adapter_health_refs: &args.adapter_health_refs,
            queue_depth: args.queue_depth,
            max_queue_depth: args.max_queue_depth,
            control_loop_refs: &args.control_loop_refs,
            resource_pressure_refs: &args.resource_pressure_refs,
            retention_drift_refs: &args.retention_drift_refs,
            source_gate_freshness_refs: &args.source_gate_freshness_refs,
            live_transport_refs: &args.live_transport_refs,
            import_export_failure_refs: &args.import_export_failure_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "observability-slo",
        subject: args.snapshot_name,
        decision: args.decision,
    })
}

pub(in super::super) fn runbook_check(
    args: super::super::super::super::def::ops::RunbookCheckArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    Ok(super::super::Emission {
        value: molten::launch::runbook_check_value(&molten::launch::RunbookCheckInput {
            decision: &args.decision,
            runbook_name: &args.runbook_name,
            operation: &args.operation,
            canonical_artifact_refs: &args.canonical_artifact_refs,
            denial_fixture_refs: &args.denial_fixture_refs,
            auxiliary_log_refs: &args.auxiliary_log_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "runbook-check",
        subject: args.runbook_name,
        decision: args.decision,
    })
}

pub(in super::super) fn pilot_decision(
    args: super::super::super::super::def::ops::PilotDecisionArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    Ok(super::super::Emission {
        value: molten::launch::pilot_decision_value(&molten::launch::PilotDecisionInput {
            decision: &args.decision,
            scope: &args.scope,
            allowed_workloads: &args.allowed_workloads,
            denied_workloads: &args.denied_workloads,
            rollback_triggers: &args.rollback_triggers,
            stop_conditions: &args.stop_conditions,
            operator_review_refs: &args.operator_review_refs,
            caveats: &args.caveats,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "pilot-decision",
        subject: args.scope,
        decision: args.decision,
    })
}
