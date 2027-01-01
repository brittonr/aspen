//! Schema ids of the harness runner and its gates, runtime admission and executors, lifecycle,
//! deterministic replay and effect handlers.

schema_ids! {
    table RUNTIME_ENTRIES;
    mod harness_core {
        HARNESS_SUITE_SCHEMA = "molten.harness.suite.v1";
        HARNESS_REPORT_SCHEMA = "molten.harness.report.v1";
        HARNESS_RUN_RECEIPT_SCHEMA = "molten.harness.run-receipt.v1";
        HARNESS_FAILURE_SCHEMA = "molten.harness.failure.v1";
        HARNESS_OBSERVATION_SCHEMA = "molten.harness.observation.v1";
        HARNESS_EFFECT_LOG_SCHEMA = "molten.harness.effect-log.v1";
        HARNESS_BUDGET_SCHEMA = "molten.harness.budget.v1";
        HARNESS_BUDGET_NICKEL_STATIC_SCHEMA = "molten.harness.budget.nickel-static.v1";
        HARNESS_BUDGET_CONTRACT_SCHEMA = "molten.harness.budget.contract-envelope.v1";
        HARNESS_BASALT_RESOURCE_PREFLIGHT_SCHEMA = "molten.harness.basalt-resource-preflight.v1";
        HARNESS_BUDGET_GATE_SCHEMA = "molten.harness.budget-gate.v1";
        HARNESS_BUDGET_USAGE_SCHEMA = "molten.harness.budget-usage.v1";
    }
    mod harness_capabilities {
        HARNESS_ACTOR_REGISTRY_SCHEMA = "molten.harness.actor-registry.v1";
        HARNESS_EXECUTOR_PREFLIGHTS_SCHEMA = "molten.harness.executor-preflights.v1";
        HARNESS_EXECUTOR_CONFORMANCE_SCHEMA = "molten.harness.executor-conformance.v1";
        HARNESS_CAPABILITIES_SCHEMA = "molten.harness.capabilities.v1";
        HARNESS_CAPABILITY_CONTRACT_SCHEMA = "molten.harness.capability.contract-envelope.v1";
        HARNESS_BASALT_AUTHORITY_PREFLIGHT_SCHEMA = "molten.harness.basalt-authority-preflight.v1";
        HARNESS_UCAN_PROOFSET_SCHEMA = "molten.harness.ucan-proofset.v1";
        HARNESS_CAPABILITY_GATE_SCHEMA = "molten.harness.capability-gate.v1";
    }
    mod harness_policy {
        HARNESS_POLICY_SCHEMA = "molten.harness.policy.v1";
        HARNESS_POLICY_NICKEL_STATIC_SCHEMA = "molten.harness.policy.nickel-static.v1";
        HARNESS_POLICY_CONTRACT_SCHEMA = "molten.harness.policy.contract-envelope.v1";
        HARNESS_BASALT_POLICY_PREFLIGHT_SCHEMA = "molten.harness.basalt-policy-preflight.v1";
        HARNESS_POLICY_GATE_SCHEMA = "molten.harness.policy-gate.v1";
        HARNESS_REPRO_BUNDLE_SCHEMA = "molten.harness.repro-bundle.v1";
        HARNESS_REPRO_SEAL_SCHEMA = "molten.harness.repro-seal.v1";
        HARNESS_REPRO_VERIFY_RECEIPT_SCHEMA = "molten.harness.repro-verify-receipt.v1";
    }
    mod harness_redaction {
        HARNESS_REDACTION_POLICY_SCHEMA = "molten.harness.redaction-policy.v1";
        HARNESS_REDACTION_GATE_SCHEMA = "molten.harness.redaction-gate.v1";
        HARNESS_REDACTION_PROFILE_SCHEMA = "molten.harness.redaction-profile.v1";
        HARNESS_REDACTION_TRANSFORM_MANIFEST_SCHEMA = "molten.harness.redaction-transform-manifest.v1";
        HARNESS_REDACTION_TRANSFORM_RECEIPT_SCHEMA = "molten.harness.redaction-transform.v1";
        HARNESS_GOLDEN_TRACE_UPDATE_RECEIPT_SCHEMA = "molten.harness.golden-trace-update-receipt.v1";
        HARNESS_UPGRADE_REPLAY_RECEIPT_SCHEMA = "molten.harness.upgrade-replay-receipt.v1";
        HARNESS_DETERMINISTIC_MULTIPEER_RECEIPT_SCHEMA = "molten.harness.deterministic-multipeer-receipt.v1";
        HARNESS_GATE_RECEIPT_SCHEMA = "molten.harness.gate-receipt.v1";
    }
    mod admission {
        RUNTIME_ADMISSION_DECISION_SCHEMA = "molten.runtime.admission-decision.v1";
        RUNTIME_ACTOR_INPUT_SCHEMA = "molten.runtime.actor-input.v1";
        RUNTIME_HOSTCALL_REQUEST_SCHEMA = "molten.runtime.hostcall-request.v1";
        RUNTIME_HOSTCALL_DECISION_SCHEMA = "molten.runtime.hostcall-decision.v1";
        RUNTIME_ACTOR_OUTPUT_SCHEMA = "molten.runtime.actor-output.v1";
        RUNTIME_EXECUTOR_PREFLIGHT_SCHEMA = "molten.runtime.executor-preflight.v1";
        RUNTIME_STEEL_EXECUTOR_SCHEMA = "molten.runtime.steel-executor.v1";
        RUNTIME_STEEL_REVIEW_RECEIPT_SCHEMA = "molten.runtime.steel-review-receipt.v1";
        RUNTIME_STEEL_EXECUTION_RECEIPT_SCHEMA = "molten.runtime.steel-execution-receipt.v1";
        RUNTIME_WASM_EXECUTOR_SCHEMA = "molten.runtime.wasm-executor.v1";
    }
    mod executors {
        RUNTIME_WASM_INSPECTION_RECEIPT_SCHEMA = "molten.runtime.wasm-inspection-receipt.v1";
        RUNTIME_WASM_EXECUTION_RECEIPT_SCHEMA = "molten.runtime.wasm-execution-receipt.v1";
        RUNTIME_WASM_ABI_SCHEMA = "molten.wasm.abi.v1";
        RUNTIME_ADAPTER_EXECUTOR_SCHEMA = "molten.runtime.adapter-executor.v1";
        RUNTIME_ADAPTER_PREFLIGHT_RECEIPT_SCHEMA = "molten.runtime.adapter-preflight-receipt.v1";
        RUNTIME_REMOTE_PROXY_EXECUTOR_SCHEMA = "molten.runtime.remote-proxy-executor.v1";
        RUNTIME_REMOTE_PROXY_PREFLIGHT_RECEIPT_SCHEMA = "molten.runtime.remote-proxy-preflight-receipt.v1";
        RUNTIME_CAPABILITY_AUTHORIZATION_SCHEMA = "molten.runtime.capability-authorization.v1";
        RUNTIME_PREDICATE_RECEIPT_SCHEMA = "molten.runtime.predicate-receipt.v1";
    }
    mod lifecycle {
        LIFECYCLE_TRANSITION_SCHEMA = "molten.lifecycle.transition.v1";
        LIFECYCLE_TRANSITION_RECEIPT_SCHEMA = "molten.lifecycle.transition-receipt.v1";
        LIFECYCLE_TRACE_EVENT_SCHEMA = "molten.lifecycle.trace-event.v1";
        LIFECYCLE_TURN_FAILURE_SCHEMA = "molten.lifecycle.turn-failure.v1";
        LIFECYCLE_SCOPE_CLEANUP_SCHEMA = "molten.lifecycle.scope-cleanup.v1";
        LIFECYCLE_MONITOR_RECEIPT_SCHEMA = "molten.lifecycle.monitor-receipt.v1";
        LIFECYCLE_SUPERVISOR_DECISION_SCHEMA = "molten.lifecycle.supervisor-decision.v1";
        LIFECYCLE_SERVICE_ASSERTION_SCHEMA = "molten.lifecycle.service-assertion.v1";
    }
    mod vat_state {
        RUNTIME_VAT_OBJECT_REF_SCHEMA = "molten.runtime.vat-object-ref.v1";
        RUNTIME_VAT_FIXTURE_RUN_SCHEMA = "molten.runtime.vat-fixture-run.v1";
        RUNTIME_VAT_SNAPSHOT_SCHEMA = "molten.runtime.vat-snapshot.v1";
        RUNTIME_VAT_OBJECT_UPGRADE_RECIPE_SCHEMA = "molten.runtime.vat-object-upgrade-recipe.v1";
        RUNTIME_VAT_RESTORE_RECEIPT_SCHEMA = "molten.runtime.vat-restore-receipt.v1";
        RUNTIME_VAT_PROMISE_FIXTURE_SCHEMA = "molten.runtime.vat-promise-fixture.v1";
        RUNTIME_VAT_AMBIENT_AUTHORITY_FIXTURE_SCHEMA = "molten.runtime.vat-ambient-authority-fixture.v1";
    }
    mod vat_fixtures {
        RUNTIME_VAT_RIGHTS_FIXTURE_SCHEMA = "molten.runtime.vat-rights-fixture.v1";
        RUNTIME_VAT_DISTRIBUTED_REF_FIXTURE_SCHEMA = "molten.runtime.vat-distributed-ref-fixture.v1";
        RUNTIME_VAT_TIME_TRAVEL_FIXTURE_SCHEMA = "molten.runtime.vat-time-travel-fixture.v1";
        RUNTIME_VAT_REPLAY_FIXTURE_SCHEMA = "molten.runtime.vat-replay-fixture.v1";
        RUNTIME_VAT_AUTHORITY_GRAPH_FIXTURE_SCHEMA = "molten.runtime.vat-authority-graph-fixture.v1";
        RUNTIME_VAT_PORTABLE_STORAGE_FIXTURE_SCHEMA = "molten.runtime.vat-portable-storage-fixture.v1";
    }
    mod determinism {
        DETERMINISTIC_RUN_IDENTITY_SCHEMA = "molten.determinism.run-identity.v1";
        DETERMINISTIC_TURN_JOURNAL_SCHEMA = "molten.determinism.turn-journal.v1";
        DETERMINISTIC_EFFECT_LOG_SCHEMA = "molten.determinism.effect-log.v1";
        DETERMINISTIC_FIXTURE_RECORD_SCHEMA = "molten.determinism.fixture-record.v1";
        DETERMINISTIC_REPLAY_VERIFY_SCHEMA = "molten.determinism.replay-verify.v1";
        DETERMINISTIC_FIRST_DIVERGENCE_SCHEMA = "molten.determinism.first-divergence.v1";
        DETERMINISTIC_REPLAY_ROLLUP_SCHEMA = "molten.determinism.replay-rollup.v1";
        DETERMINISTIC_REPLAY_INDEX_SCHEMA = "molten.determinism.replay-index.v1";
        DETERMINISTIC_CHAOS_SCHEDULE_SCHEMA = "molten.determinism.chaos-schedule.v1";
        DETERMINISTIC_TRACE_PRIVACY_SCHEMA = "molten.determinism.trace-privacy.v1";
        DETERMINISTIC_INTEGRATION_GATE_SCHEMA = "molten.determinism.integration-gate.v1";
    }
    mod effects {
        EFFECT_MANIFEST_SCHEMA = "molten.effects.manifest.v1";
        EFFECT_HANDLER_PROFILE_SCHEMA = "molten.effects.handler-profile.v1";
        EFFECT_HANDLER_BINDING_SCHEMA = "molten.effects.handler-binding.v1";
        EFFECT_BINDING_RECEIPT_SCHEMA = "molten.effects.binding-receipt.v1";
        EFFECT_REQUEST_SCHEMA = "molten.effects.request.v1";
        EFFECT_RESPONSE_SCHEMA = "molten.effects.response.v1";
        EFFECT_HANDLE_SCHEMA = "molten.effects.handle.v1";
        EFFECT_COMPOUND_HANDLER_SCHEMA = "molten.effects.compound-handler-profile.v1";
        EFFECT_DYNAMIC_OPERATION_SCHEMA = "molten.effects.dynamic-operation.v1";
        EFFECT_HANDLE_CLEANUP_SCHEMA = "molten.effects.handle-cleanup.v1";
    }
}
