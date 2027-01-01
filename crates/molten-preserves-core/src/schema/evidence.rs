//! Schema ids of evidence ledgers and chains, retention, provenance, production readiness, operator
//! release evidence and Octet source gates.

schema_ids! {
    table EVIDENCE_ENTRIES;
    mod ledger {
        EVIDENCE_LEDGER_IMPORT_RECEIPT_SCHEMA = "molten.evidence.ledger-import-receipt.v1";
        EVIDENCE_LEDGER_EXPORT_RECEIPT_SCHEMA = "molten.evidence.ledger-export-receipt.v1";
        EVIDENCE_LEDGER_GC_RECEIPT_SCHEMA = "molten.evidence.ledger-gc-receipt.v1";
        EVIDENCE_SIGNED_RECEIPT_SCHEMA = "molten.evidence.signed-receipt.v1";
        EVIDENCE_SIGNED_RECEIPT_KEY_SCHEMA = "molten.evidence.signed-receipt-key.v1";
        EVIDENCE_SIGNED_RECEIPT_KEY_REVOCATION_SCHEMA = "molten.evidence.signed-receipt-key-revocation.v1";
    }
    mod retention_pins {
        RETENTION_CLASS_SCHEMA = "molten.retention.class.v1";
        RETENTION_PIN_SCHEMA = "molten.retention.pin.v1";
        RETENTION_REFERENCE_INDEX_SCHEMA = "molten.retention.reference-index.v1";
        RETENTION_EVIDENCE_ADMISSION_SCHEMA = "molten.retention.evidence-admission.v1";
        RETENTION_REMOTE_GC_CLEARANCE_SCHEMA = "molten.retention.remote-gc-clearance.v1";
        RETENTION_REMOTE_GC_CLEARANCE_REQUEST_SCHEMA = "molten.retention.remote-gc-clearance-request.v1";
        RETENTION_REMOTE_GC_CLEARANCE_RESPONSE_SCHEMA = "molten.retention.remote-gc-clearance-response.v1";
        RETENTION_REMOTE_GC_CLEARANCE_IMPORT_SCHEMA = "molten.retention.remote-gc-clearance-import.v1";
        RETENTION_REMOTE_GC_CLEARANCE_LIVE_WORKFLOW_SCHEMA = "molten.retention.remote-gc-clearance-live-workflow.v1";
    }
    mod retention_gc {
        RETENTION_GC_PLAN_SCHEMA = "molten.retention.gc-plan.v1";
        RETENTION_GC_APPLY_SCHEMA = "molten.retention.gc-apply.v1";
        RETENTION_GC_EXECUTE_SCHEMA = "molten.retention.gc-execute.v1";
        RETENTION_GC_AUDIT_SCHEMA = "molten.retention.gc-audit.v1";
        RETENTION_CANDIDATE_EXPLAIN_SCHEMA = "molten.retention.candidate-explain.v1";
        RETENTION_CANDIDATE_BUNDLE_SCHEMA = "molten.retention.candidate-bundle.v1";
        RETENTION_CANDIDATE_BUNDLE_PROFILE_SCHEMA = "molten.retention.candidate-bundle-profile.v1";
        RETENTION_CANDIDATE_BUNDLE_VERIFY_SCHEMA = "molten.retention.candidate-bundle-verify.v1";
        RETENTION_RECEIPT_SCHEMA = "molten.retention.receipt.v1";
        RETENTION_TOMBSTONE_SCHEMA = "molten.retention.tombstone.v1";
    }
    mod chains {
        EVIDENCE_CHAIN_LINK_SCHEMA = "molten.evidence.chain-link.v1";
        EVIDENCE_CHAIN_APPEND_RECEIPT_SCHEMA = "molten.evidence.chain-append-receipt.v1";
        EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA = "molten.evidence.chain-verify-receipt.v1";
        EVIDENCE_CHAIN_PREDICATE_RECEIPT_SCHEMA = "molten.evidence.chain-predicate-receipt.v1";
        EVIDENCE_CHAIN_FORK_EVIDENCE_SCHEMA = "molten.evidence.chain-fork-evidence.v1";
        EVIDENCE_CHAIN_ANCHOR_SCHEMA = "molten.evidence.chain-anchor.v1";
        EVIDENCE_CHAIN_CHECKPOINT_SCHEMA = "molten.evidence.chain-checkpoint.v2";
        EVIDENCE_CHAIN_SEGMENT_BUNDLE_SCHEMA = "molten.evidence.chain-segment-bundle.v1";
        IROH_REPRO_EXCHANGE_RECEIPT_SCHEMA = "molten.transport.iroh-repro-exchange-receipt.v1";
        IROH_CHAIN_EXCHANGE_RECEIPT_SCHEMA = "molten.transport.iroh-chain-exchange-receipt.v1";
    }
    mod prod_soak {
        NIXOS_VM_TOPOLOGY_SCHEMA = "molten.testing.nixos-vm.topology.v1";
        NIXOS_VM_NODE_EVIDENCE_SCHEMA = "molten.testing.nixos-vm.node-evidence.v1";
        NIXOS_VM_TEST_RUN_SCHEMA = "molten.testing.nixos-vm.test-run.v1";
        PROD_SOAK_EVIDENCE_EXPORT_SCHEMA = "molten.prod-soak.evidence-export.v1";
        PROD_SOAK_DURABILITY_SCHEMA = "molten.prod-soak.durability.v1";
        PROD_SOAK_FAULT_CASE_SCHEMA = "molten.prod-soak.fault-case.v1";
        PROD_SOAK_FAULT_MATRIX_SCHEMA = "molten.prod-soak.fault-matrix.v1";
        PROD_SOAK_RESOURCE_ENVELOPE_SCHEMA = "molten.prod-soak.resource-envelope.v1";
        PROD_SOAK_RUN_SCHEMA = "molten.prod-soak.run.v1";
    }
    mod prod_ops {
        PROD_OPS_DEPLOYMENT_PROFILE_SCHEMA = "molten.prod-ops.deployment-profile.v1";
        PROD_OPS_BACKUP_RESTORE_DRILL_SCHEMA = "molten.prod-ops.backup-restore-drill.v1";
        PROD_OPS_UPGRADE_ROLLBACK_DRILL_SCHEMA = "molten.prod-ops.upgrade-rollback-drill.v1";
        PROD_OPS_OBSERVABILITY_SLO_SCHEMA = "molten.prod-ops.observability-slo.v1";
        PROD_OPS_RUNBOOK_CHECK_SCHEMA = "molten.prod-ops.runbook-check.v1";
        PROD_SECURITY_THREAT_MODEL_SCHEMA = "molten.prod-security.threat-model.v1";
        PROD_SECURITY_DRILL_SCHEMA = "molten.prod-security.drill.v1";
        PROD_SECURITY_REDACTION_AUDIT_SCHEMA = "molten.prod-security.redaction-audit.v1";
        PROD_SECURITY_SUPPLY_CHAIN_REVIEW_SCHEMA = "molten.prod-security.supply-chain-review.v1";
        PROD_SECURITY_BOUNDARY_NEGATIVE_SUITE_SCHEMA = "molten.prod-security.boundary-negative-suite.v1";
        PROD_SECURITY_READINESS_REPORT_SCHEMA = "molten.prod-security.readiness-report.v1";
    }
    mod operator_flow {
        PROD_RELEASE_PILOT_DECISION_SCHEMA = "molten.prod-release.pilot-decision.v1";
        PROD_RELEASE_CANDIDATE_GATE_SCHEMA = "molten.prod-release.candidate-gate.v2";
        OPERATOR_WORKFLOW_SCHEMA = "molten.operator.workflow.v1";
        OPERATOR_STEP_SCHEMA = "molten.operator.step.v1";
        OPERATOR_CHECKPOINT_SCHEMA = "molten.operator.checkpoint.v1";
        OPERATOR_DOGFOOD_REPORT_SCHEMA = "molten.operator.dogfood-report.v1";
        OPERATOR_RELEASE_GATE_RECEIPT_SCHEMA = "molten.operator.release-gate-receipt.v1";
        OPERATOR_NIX_DOGFOOD_EVIDENCE_SCHEMA = "molten.operator.nix-dogfood-evidence.v1";
        OPERATOR_NIX_DOGFOOD_VERIFY_RECEIPT_SCHEMA = "molten.operator.nix-dogfood-verify-receipt.v1";
        OPERATOR_RELEASE_EVIDENCE_BUNDLE_SCHEMA = "molten.operator.release-evidence-bundle.v1";
        OPERATOR_RELEASE_EVIDENCE_BUNDLE_VERIFY_RECEIPT_SCHEMA =
            "molten.operator.release-evidence-bundle-verify-receipt.v1";
        OPERATOR_RELEASE_PROMOTION_GATE_RECEIPT_SCHEMA = "molten.operator.release-promotion-gate-receipt.v1";
    }
    mod provenance_release {
        OPERATOR_RELEASE_PROMOTION_SUMMARY_SCHEMA = "molten.operator.release-promotion-summary.v1";
        OPERATOR_RELEASE_EXPORT_MANIFEST_SCHEMA = "molten.operator.release-export-manifest.v1";
        OPERATOR_RELEASE_EXPORT_VERIFY_RECEIPT_SCHEMA = "molten.operator.release-export-verify-receipt.v1";
        PROVENANCE_RECORD_SCHEMA = "molten.provenance.record.v1";
        PROVENANCE_RECEIPT_SCHEMA = "molten.provenance.receipt.v1";
        PROVENANCE_BUILD_RECORD_SCHEMA = "molten.provenance.build-record.v1";
        PROVENANCE_BUILD_VERIFY_RECEIPT_SCHEMA = "molten.provenance.build-verify-receipt.v1";
    }
    mod octet_artifacts {
        OCTET_GATE_POLICY_SCHEMA = "molten.octet.gate-policy.v1";
        OCTET_GATE_RECEIPT_SCHEMA = "molten.octet.gate-receipt.v1";
        OCTET_STRUCTURED_FINDINGS_SCHEMA = "molten.octet.structured-findings.v1";
        OCTET_FINGERPRINT_EVIDENCE_SCHEMA = "molten.octet.fingerprint-evidence.v1";
        OCTET_COMMAND_ARTIFACT_SCHEMA = "molten.octet.command-artifact.v1";
        OCTET_STATUS_ARTIFACT_SCHEMA = "molten.octet.status-artifact.v1";
        OCTET_SUMMARY_ARTIFACT_SCHEMA = "molten.octet.summary-artifact.v1";
        OCTET_OBJECT_CORPUS_ARTIFACT_SCHEMA = "molten.octet.object-corpus-artifact.v1";
    }
    mod octet_policies {
        OCTET_ARTIFACT_LEDGER_RECEIPT_SCHEMA = "molten.octet.artifact-ledger-receipt.v1";
        OCTET_WARNING_BASELINE_SCHEMA = "molten.octet.warning-baseline.v1";
        OCTET_BASELINE_RECEIPT_SCHEMA = "molten.octet.baseline-receipt.v1";
        OCTET_REVIEW_MANIFEST_SCHEMA = "molten.octet.review-manifest.v1";
        OCTET_SOURCE_GATE_REQUIREMENT_SCHEMA = "molten.octet.source-gate-requirement.v1";
        OCTET_SOURCE_GATE_VALIDATION_SCHEMA = "molten.octet.source-gate-validation.v1";
        OCTET_REMEDIATION_PLAN_SCHEMA = "molten.octet.remediation-plan.v1";
    }
}
