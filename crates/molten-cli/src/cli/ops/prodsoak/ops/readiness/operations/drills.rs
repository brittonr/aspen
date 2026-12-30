pub(in super::super) fn deployment_profile(
    args: super::super::super::super::command::ops::DeploymentProfileArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let super::super::super::super::command::ops::DeploymentProfileArgs {
        decision,
        profile_name,
        schema_id,
        schema_version,
        source_language,
        profile_identity,
        profile_ref,
        state_layout_refs,
        required_adapter_refs,
        source_gate_refs,
        resource_limit_refs,
        redaction_setting_refs,
        live_transport_refs,
        startup_expectation_refs,
        shutdown_expectation_refs,
        diagnostics,
        out,
    } = args;
    let profile_identity = profile_identity.unwrap_or_else(|| profile_name.clone());
    Ok(super::super::Emission {
        value: molten::launch::deployment_profile_value(&molten::launch::DeploymentProfileInput {
            decision: &decision,
            profile_name: &profile_name,
            schema_id: &schema_id,
            schema_version,
            source_language: &source_language,
            profile_identity: &profile_identity,
            profile_ref: &profile_ref,
            state_layout_refs: &state_layout_refs,
            required_adapter_refs: &required_adapter_refs,
            source_gate_refs: &source_gate_refs,
            resource_limit_refs: &resource_limit_refs,
            redaction_setting_refs: &redaction_setting_refs,
            live_transport_refs: &live_transport_refs,
            startup_expectation_refs: &startup_expectation_refs,
            shutdown_expectation_refs: &shutdown_expectation_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "deployment-profile",
        subject: profile_name,
        decision,
    })
}

pub(in super::super) fn backup_restore_drill(
    args: super::super::super::super::command::ops::BackupRestoreDrillArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let super::super::super::super::command::ops::BackupRestoreDrillArgs {
        decision,
        drill_name,
        ledger_refs,
        redb_refs,
        chunk_refs,
        identity_refs,
        retention_pin_refs,
        source_gate_refs,
        restore_verification_refs,
        tamper_denial_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::super::Emission {
        value: molten::launch::backup_restore_drill_value(&molten::launch::BackupRestoreDrillInput {
            decision: &decision,
            drill_name: &drill_name,
            ledger_refs: &ledger_refs,
            redb_refs: &redb_refs,
            chunk_refs: &chunk_refs,
            identity_refs: &identity_refs,
            retention_pin_refs: &retention_pin_refs,
            source_gate_refs: &source_gate_refs,
            restore_verification_refs: &restore_verification_refs,
            tamper_denial_refs: &tamper_denial_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "backup-restore-drill",
        subject: drill_name,
        decision,
    })
}

pub(in super::super) fn upgrade_rollback_drill(
    args: super::super::super::super::command::ops::UpgradeRollbackDrillArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let super::super::super::super::command::ops::UpgradeRollbackDrillArgs {
        decision,
        plan_name,
        migration_refs,
        smoke_refs,
        rollback_eligibility_refs,
        irreversible_exclusion_refs,
        post_rollback_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::super::Emission {
        value: molten::launch::upgrade_rollback_drill_value(&molten::launch::UpgradeRollbackDrillInput {
            decision: &decision,
            plan_name: &plan_name,
            migration_refs: &migration_refs,
            smoke_refs: &smoke_refs,
            rollback_eligibility_refs: &rollback_eligibility_refs,
            irreversible_exclusion_refs: &irreversible_exclusion_refs,
            post_rollback_refs: &post_rollback_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "upgrade-rollback-drill",
        subject: plan_name,
        decision,
    })
}

pub(in super::super) fn observability_slo(
    args: super::super::super::super::command::ops::ObservabilitySloArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let super::super::super::super::command::ops::ObservabilitySloArgs {
        decision,
        snapshot_name,
        adapter_health_refs,
        queue_depth,
        max_queue_depth,
        control_loop_refs,
        resource_pressure_refs,
        retention_drift_refs,
        source_gate_freshness_refs,
        live_transport_refs,
        import_export_failure_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::super::Emission {
        value: molten::launch::observability_slo_value(&molten::launch::ObservabilitySloInput {
            decision: &decision,
            snapshot_name: &snapshot_name,
            adapter_health_refs: &adapter_health_refs,
            queue_depth,
            max_queue_depth,
            control_loop_refs: &control_loop_refs,
            resource_pressure_refs: &resource_pressure_refs,
            retention_drift_refs: &retention_drift_refs,
            source_gate_freshness_refs: &source_gate_freshness_refs,
            live_transport_refs: &live_transport_refs,
            import_export_failure_refs: &import_export_failure_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "observability-slo",
        subject: snapshot_name,
        decision,
    })
}

pub(in super::super) fn runbook_check(
    args: super::super::super::super::command::ops::RunbookCheckArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let super::super::super::super::command::ops::RunbookCheckArgs {
        decision,
        runbook_name,
        operation,
        canonical_artifact_refs,
        denial_fixture_refs,
        auxiliary_log_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::super::Emission {
        value: molten::launch::runbook_check_value(&molten::launch::RunbookCheckInput {
            decision: &decision,
            runbook_name: &runbook_name,
            operation: &operation,
            canonical_artifact_refs: &canonical_artifact_refs,
            denial_fixture_refs: &denial_fixture_refs,
            auxiliary_log_refs: &auxiliary_log_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "runbook-check",
        subject: runbook_name,
        decision,
    })
}

pub(in super::super) fn pilot_decision(
    args: super::super::super::super::command::ops::PilotDecisionArgs,
) -> super::super::super::Outcome<super::super::Emission> {
    let super::super::super::super::command::ops::PilotDecisionArgs {
        decision,
        scope,
        allowed_workloads,
        denied_workloads,
        rollback_triggers,
        stop_conditions,
        operator_review_refs,
        caveats,
        diagnostics,
        out,
    } = args;
    Ok(super::super::Emission {
        value: molten::launch::pilot_decision_value(&molten::launch::PilotDecisionInput {
            decision: &decision,
            scope: &scope,
            allowed_workloads: &allowed_workloads,
            denied_workloads: &denied_workloads,
            rollback_triggers: &rollback_triggers,
            stop_conditions: &stop_conditions,
            operator_review_refs: &operator_review_refs,
            caveats: &caveats,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "pilot-decision",
        subject: scope,
        decision,
    })
}
