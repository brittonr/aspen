use super::super::super::super::command::ops;
use super::super::super::Outcome;
use super::super::Emission;

pub(in super::super) fn deployment_profile(args: ops::DeploymentProfileArgs) -> Outcome<Emission> {
    let ops::DeploymentProfileArgs {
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
    Ok(Emission {
        value: molten::prod_readiness::deployment_profile_value(&molten::prod_readiness::DeploymentProfileInput {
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

pub(in super::super) fn backup_restore_drill(args: ops::BackupRestoreDrillArgs) -> Outcome<Emission> {
    let ops::BackupRestoreDrillArgs {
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
    Ok(Emission {
        value: molten::prod_readiness::backup_restore_drill_value(&molten::prod_readiness::BackupRestoreDrillInput {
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

pub(in super::super) fn upgrade_rollback_drill(args: ops::UpgradeRollbackDrillArgs) -> Outcome<Emission> {
    let ops::UpgradeRollbackDrillArgs {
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
    Ok(Emission {
        value: molten::prod_readiness::upgrade_rollback_drill_value(
            &molten::prod_readiness::UpgradeRollbackDrillInput {
                decision: &decision,
                plan_name: &plan_name,
                migration_refs: &migration_refs,
                smoke_refs: &smoke_refs,
                rollback_eligibility_refs: &rollback_eligibility_refs,
                irreversible_exclusion_refs: &irreversible_exclusion_refs,
                post_rollback_refs: &post_rollback_refs,
                diagnostics: &diagnostics,
            },
        )?,
        out,
        kind: "upgrade-rollback-drill",
        subject: plan_name,
        decision,
    })
}

pub(in super::super) fn observability_slo(args: ops::ObservabilitySloArgs) -> Outcome<Emission> {
    let ops::ObservabilitySloArgs {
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
    Ok(Emission {
        value: molten::prod_readiness::observability_slo_value(&molten::prod_readiness::ObservabilitySloInput {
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

pub(in super::super) fn runbook_check(args: ops::RunbookCheckArgs) -> Outcome<Emission> {
    let ops::RunbookCheckArgs {
        decision,
        runbook_name,
        operation,
        canonical_artifact_refs,
        denial_fixture_refs,
        auxiliary_log_refs,
        diagnostics,
        out,
    } = args;
    Ok(Emission {
        value: molten::prod_readiness::runbook_check_value(&molten::prod_readiness::RunbookCheckInput {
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

pub(in super::super) fn pilot_decision(args: ops::PilotDecisionArgs) -> Outcome<Emission> {
    let ops::PilotDecisionArgs {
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
    Ok(Emission {
        value: molten::prod_readiness::pilot_decision_value(&molten::prod_readiness::PilotDecisionInput {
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
