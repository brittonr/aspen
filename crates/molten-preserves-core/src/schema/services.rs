//! Schema ids of services, plugins, coordination, protocol sessions, the control plane and
//! resources.

schema_ids! {
    table SERVICES_ENTRIES;
    mod plugins {
        PLUGIN_MANIFEST_SCHEMA = "molten.plugin.manifest.v1";
        PLUGIN_HOST_ABI_SCHEMA = "molten.plugin.host-abi.v1";
        PLUGIN_HOST_ABI_RESULT_SCHEMA = "molten.plugin.host-abi-result.v1";
        PLUGIN_INSTALL_RECEIPT_SCHEMA = "molten.plugin.install-receipt.v1";
        PLUGIN_PERMISSION_RECEIPT_SCHEMA = "molten.plugin.permission-receipt.v1";
        PLUGIN_LIFECYCLE_RECEIPT_SCHEMA = "molten.plugin.lifecycle-receipt.v1";
        PLUGIN_HOSTCALL_RECEIPT_SCHEMA = "molten.plugin.hostcall-receipt.v1";
        PLUGIN_CAPABILITY_GRANT_SCHEMA = "molten.plugin.capability-grant.v1";
        PLUGIN_HEALTH_RECEIPT_SCHEMA = "molten.plugin.health-receipt.v1";
        PLUGIN_UPGRADE_RECEIPT_SCHEMA = "molten.plugin.upgrade-receipt.v1";
        PLUGIN_REMOVAL_RECEIPT_SCHEMA = "molten.plugin.removal-receipt.v1";
    }
    mod coordination {
        PLUGIN_EXTENSION_CONTRACT_SCHEMA = "molten.plugin.extension-contract.v1";
        PLUGIN_EXTENSION_NEGOTIATION_RECEIPT_SCHEMA = "molten.plugin.extension-negotiation-receipt.v1";
        PLUGIN_EXTENSION_COMPATIBILITY_RECEIPT_SCHEMA = "molten.plugin.extension-compatibility-receipt.v1";
        COORDINATION_SERVICE_MANIFEST_SCHEMA = "molten.coordination.service-manifest.v1";
        COORDINATION_REQUEST_SCHEMA = "molten.coordination.request.v1";
        COORDINATION_RECEIPT_SCHEMA = "molten.coordination.receipt.v2";
        COORDINATION_FENCING_TOKEN_SCHEMA = "molten.coordination.fencing-token.v1";
        COORDINATION_STATE_SNAPSHOT_SCHEMA = "molten.coordination.state-snapshot.v2";
        COORDINATION_STATUS_ASSERTION_SCHEMA = "molten.coordination.status-assertion.v3";
        COORDINATION_APPLY_REPORT_SCHEMA = "molten.coordination.apply-report.v1";
        RESOURCE_GRANT_SCHEMA = "molten.resources.grant.v1";
    }
    mod telemetry {
        SERVICE_MONITOR_NOTIFICATION_SCHEMA = "molten.service.monitor-notification.v1";
        SERVICE_FAILURE_MARKER_SCHEMA = "molten.service.failure.v1";
        SERVICE_RETRACTION_SCHEMA = "molten.service.retraction.v1";
        SERVICE_RETENTION_INPUT_SCHEMA = "molten.service.retention-input.v1";
        SERVICE_OWNED_STATE_SCHEMA = "molten.service.owned-state.v1";
        SERVICE_RUNTIME_SUITE_SCHEMA = "molten.service.runtime-suite.v1";
        SERVICE_RUNTIME_REPORT_SCHEMA = "molten.service.runtime-report.v1";
        SERVICE_READINESS_ASSERTION_SCHEMA = "molten.service.readiness.v1";
        SERVICE_REPLAY_IDENTITY_SCHEMA = "molten.service.replay-identity.v1";
        SERVICE_TURN_CONTEXT_SCHEMA = "molten.service.turn-context.v1";
    }
    mod protocols {
        PROTOCOL_MANIFEST_SCHEMA = "molten.protocol.manifest.v1";
        PROTOCOL_INSTALL_RECEIPT_SCHEMA = "molten.protocol.install-receipt.v1";
        PROTOCOL_ENDPOINT_SCHEMA = "molten.protocol.endpoint.v1";
        PROTOCOL_LOCAL_STATE_SCHEMA = "molten.protocol.local-state.v1";
        PROTOCOL_SESSION_STATE_SCHEMA = "molten.protocol.session-state.v1";
        PROTOCOL_MESSAGE_SCHEMA = "molten.protocol.message.v1";
        PROTOCOL_OPERATION_RECEIPT_SCHEMA = "molten.protocol.operation-receipt.v1";
        PROTOCOL_SESSION_GATE_RECEIPT_SCHEMA = "molten.protocol.session-gate-receipt.v1";
    }
    mod raft {
        RAFT_GROUP_MANIFEST_SCHEMA = "molten.raft.group-manifest.v1";
        RAFT_COMMAND_ENVELOPE_SCHEMA = "molten.raft.command-envelope.v1";
        RAFT_LOG_ENTRY_SCHEMA = "molten.raft.log-entry.v1";
        RAFT_COMMIT_RECEIPT_SCHEMA = "molten.raft.commit-receipt.v2";
        RAFT_READ_RECEIPT_SCHEMA = "molten.raft.read-receipt.v2";
        RAFT_SNAPSHOT_SCHEMA = "molten.raft.snapshot.v1";
        RAFT_RECOVERY_RECEIPT_SCHEMA = "molten.raft.recovery-receipt.v1";
        RAFT_PREDICATE_RECEIPT_SCHEMA = "molten.raft.predicate-receipt.v2";
    }
    mod resources {
        CONTROL_REGISTRY_COMMAND_SCHEMA = "molten.control-registry.command.v1";
        CONTROL_REGISTRY_STATE_SCHEMA = "molten.control-registry.state.v1";
        CONTROL_REGISTRY_RECEIPT_SCHEMA = "molten.control-registry.receipt.v1";
        RESOURCE_CONSUMPTION_SCHEMA = "molten.resources.consumption.v1";
        RESOURCE_RECEIPT_SCHEMA = "molten.resources.receipt.v1";
        RESOURCE_SCHEDULER_SCHEMA = "molten.resources.scheduler.v1";
    }
    mod supervision_core {
        SERVICE_MANIFEST_SCHEMA = "molten.service.manifest.v1";
        SERVICE_DEMAND_SCHEMA = "molten.service.demand.v1";
        SERVICE_STATUS_SCHEMA = "molten.service.status.v1";
        SERVICE_SUPERVISOR_SCHEMA = "molten.service.supervisor.v1";
        SERVICE_LINK_SCHEMA = "molten.service.link.v1";
        SERVICE_MONITOR_SCHEMA = "molten.service.monitor.v1";
        SERVICE_RESTART_POLICY_SCHEMA = "molten.service.restart-policy.v1";
    }
    mod supervision_lifecycle {
        SERVICE_RESTART_DECISION_SCHEMA = "molten.service.restart-decision.v1";
        SERVICE_LIFECYCLE_RECEIPT_SCHEMA = "molten.service.lifecycle-receipt.v1";
        SERVICE_CLEANUP_RECEIPT_SCHEMA = "molten.service.cleanup-receipt.v1";
        SERVICE_SUPERVISION_SUITE_SCHEMA = "molten.service.supervision-suite.v1";
        SERVICE_SUPERVISION_REPORT_SCHEMA = "molten.service.supervision-report.v1";
        SERVICE_SUPERVISION_GATE_RECEIPT_SCHEMA = "molten.service.supervision-gate-receipt.v1";
    }
}
