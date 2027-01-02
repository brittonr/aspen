pub(super) fn threat_model(
    args: super::super::super::def::hardening::ThreatModelArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::threat_model_value(&molten::launch::ThreatModelInput {
            decision: &args.decision,
            model_name: &args.model_name,
            threat_entries: &args.threat_entries,
            mapped_gate_refs: &args.mapped_gate_refs,
            drill_refs: &args.drill_refs,
            negative_suite_refs: &args.negative_suite_refs,
            unresolved_risk_refs: &args.unresolved_risk_refs,
            pilot_consequence_refs: &args.pilot_consequence_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "threat-model",
        subject: args.model_name,
        decision: args.decision,
    })
}

pub(super) fn drill(
    args: super::super::super::def::hardening::SecurityDrillArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::security_drill_value(&molten::launch::SecurityDrillInput {
            decision: &args.decision,
            drill_kind: &args.drill_kind,
            scenario: &args.scenario,
            pass_evidence_refs: &args.pass_evidence_refs,
            denial_refs: &args.denial_refs,
            cleanup_refs: &args.cleanup_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "security-drill",
        subject: args.drill_kind,
        decision: args.decision,
    })
}

pub(super) fn redaction_audit(
    args: super::super::super::def::hardening::RedactionAuditArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::redaction_audit_value(&molten::launch::RedactionAuditInput {
            decision: &args.decision,
            audit_name: &args.audit_name,
            surface_refs: &args.surface_refs,
            redaction_refs: &args.redaction_refs,
            reveal_gate_refs: &args.reveal_gate_refs,
            plaintext_denial_refs: &args.plaintext_denial_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "redaction-audit",
        subject: args.audit_name,
        decision: args.decision,
    })
}

pub(super) fn supply_chain_review(
    args: super::super::super::def::hardening::SupplyChainReviewArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::supply_chain_review_value(&molten::launch::SupplyChainReviewInput {
            decision: &args.decision,
            review_name: &args.review_name,
            release_refs: &args.release_refs,
            source_gate_refs: &args.source_gate_refs,
            provenance_refs: &args.provenance_refs,
            build_verify_refs: &args.build_verify_refs,
            signed_keyring_refs: &args.signed_keyring_refs,
            sensitive_artifact_refs: &args.sensitive_artifact_refs,
            mismatch_denial_refs: &args.mismatch_denial_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "supply-chain-review",
        subject: args.review_name,
        decision: args.decision,
    })
}

pub(super) fn boundary_negative_suite(
    args: super::super::super::def::hardening::BoundaryNegativeSuiteArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::boundary_negative_suite_value(&molten::launch::BoundaryNegativeSuiteInput {
            decision: &args.decision,
            suite_name: &args.suite_name,
            preserves_parser_refs: &args.preserves_parser_refs,
            receipt_validator_refs: &args.receipt_validator_refs,
            source_gate_refs: &args.source_gate_refs,
            repro_bundle_refs: &args.repro_bundle_refs,
            node_ingress_refs: &args.node_ingress_refs,
            provenance_refs: &args.provenance_refs,
            plugin_hostcall_refs: &args.plugin_hostcall_refs,
            malformed_denial_refs: &args.malformed_denial_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "boundary-negative-suite",
        subject: args.suite_name,
        decision: args.decision,
    })
}

pub(super) fn incident_response_drill(
    args: super::super::super::def::hardening::IncidentResponseDrillArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::incident_response_drill_value(&molten::launch::IncidentResponseDrillInput {
            decision: &args.decision,
            incident_kind: &args.incident_kind,
            scenario: &args.scenario,
            detection_refs: &args.detection_refs,
            containment_refs: &args.containment_refs,
            recovery_refs: &args.recovery_refs,
            next_step_refs: &args.next_step_refs,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "incident-response-drill",
        subject: args.incident_kind,
        decision: args.decision,
    })
}

pub(super) fn report(
    args: super::super::super::def::hardening::SecurityReadinessReportArgs,
) -> super::super::Outcome<super::Emission> {
    Ok(super::Emission {
        value: molten::launch::security_readiness_report_value(&molten::launch::SecurityReadinessReportInput {
            decision: &args.decision,
            report_name: &args.report_name,
            threat_model_refs: &args.threat_model_refs,
            supply_chain_refs: &args.supply_chain_refs,
            drill_refs: &args.drill_refs,
            redaction_audit_refs: &args.redaction_audit_refs,
            boundary_suite_refs: &args.boundary_suite_refs,
            incident_response_refs: &args.incident_response_refs,
            unresolved_risk_refs: &args.unresolved_risk_refs,
            pilot_recommendation: &args.pilot_recommendation,
            diagnostics: &args.diagnostics,
        })?,
        out: args.out,
        kind: "security-readiness-report",
        subject: args.report_name,
        decision: args.decision,
    })
}
