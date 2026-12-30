pub(super) fn threat_model(
    args: super::super::super::command::security::ThreatModelArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::ThreatModelArgs {
        decision,
        model_name,
        threat_entries,
        mapped_gate_refs,
        drill_refs,
        negative_suite_refs,
        unresolved_risk_refs,
        pilot_consequence_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::threat_model_value(&molten::launch::ThreatModelInput {
            decision: &decision,
            model_name: &model_name,
            threat_entries: &threat_entries,
            mapped_gate_refs: &mapped_gate_refs,
            drill_refs: &drill_refs,
            negative_suite_refs: &negative_suite_refs,
            unresolved_risk_refs: &unresolved_risk_refs,
            pilot_consequence_refs: &pilot_consequence_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "threat-model",
        subject: model_name,
        decision,
    })
}

pub(super) fn drill(
    args: super::super::super::command::security::SecurityDrillArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::SecurityDrillArgs {
        decision,
        drill_kind,
        scenario,
        pass_evidence_refs,
        denial_refs,
        cleanup_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::security_drill_value(&molten::launch::SecurityDrillInput {
            decision: &decision,
            drill_kind: &drill_kind,
            scenario: &scenario,
            pass_evidence_refs: &pass_evidence_refs,
            denial_refs: &denial_refs,
            cleanup_refs: &cleanup_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "security-drill",
        subject: drill_kind,
        decision,
    })
}

pub(super) fn redaction_audit(
    args: super::super::super::command::security::RedactionAuditArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::RedactionAuditArgs {
        decision,
        audit_name,
        surface_refs,
        redaction_refs,
        reveal_gate_refs,
        plaintext_denial_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::redaction_audit_value(&molten::launch::RedactionAuditInput {
            decision: &decision,
            audit_name: &audit_name,
            surface_refs: &surface_refs,
            redaction_refs: &redaction_refs,
            reveal_gate_refs: &reveal_gate_refs,
            plaintext_denial_refs: &plaintext_denial_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "redaction-audit",
        subject: audit_name,
        decision,
    })
}

pub(super) fn supply_chain_review(
    args: super::super::super::command::security::SupplyChainReviewArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::SupplyChainReviewArgs {
        decision,
        review_name,
        release_refs,
        source_gate_refs,
        provenance_refs,
        build_verify_refs,
        signed_keyring_refs,
        sensitive_artifact_refs,
        mismatch_denial_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::supply_chain_review_value(&molten::launch::SupplyChainReviewInput {
            decision: &decision,
            review_name: &review_name,
            release_refs: &release_refs,
            source_gate_refs: &source_gate_refs,
            provenance_refs: &provenance_refs,
            build_verify_refs: &build_verify_refs,
            signed_keyring_refs: &signed_keyring_refs,
            sensitive_artifact_refs: &sensitive_artifact_refs,
            mismatch_denial_refs: &mismatch_denial_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "supply-chain-review",
        subject: review_name,
        decision,
    })
}

pub(super) fn boundary_negative_suite(
    args: super::super::super::command::security::BoundaryNegativeSuiteArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::BoundaryNegativeSuiteArgs {
        decision,
        suite_name,
        preserves_parser_refs,
        receipt_validator_refs,
        source_gate_refs,
        repro_bundle_refs,
        node_ingress_refs,
        provenance_refs,
        plugin_hostcall_refs,
        malformed_denial_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::boundary_negative_suite_value(&molten::launch::BoundaryNegativeSuiteInput {
            decision: &decision,
            suite_name: &suite_name,
            preserves_parser_refs: &preserves_parser_refs,
            receipt_validator_refs: &receipt_validator_refs,
            source_gate_refs: &source_gate_refs,
            repro_bundle_refs: &repro_bundle_refs,
            node_ingress_refs: &node_ingress_refs,
            provenance_refs: &provenance_refs,
            plugin_hostcall_refs: &plugin_hostcall_refs,
            malformed_denial_refs: &malformed_denial_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "boundary-negative-suite",
        subject: suite_name,
        decision,
    })
}

pub(super) fn incident_response_drill(
    args: super::super::super::command::security::IncidentResponseDrillArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::IncidentResponseDrillArgs {
        decision,
        incident_kind,
        scenario,
        detection_refs,
        containment_refs,
        recovery_refs,
        next_step_refs,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::incident_response_drill_value(&molten::launch::IncidentResponseDrillInput {
            decision: &decision,
            incident_kind: &incident_kind,
            scenario: &scenario,
            detection_refs: &detection_refs,
            containment_refs: &containment_refs,
            recovery_refs: &recovery_refs,
            next_step_refs: &next_step_refs,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "incident-response-drill",
        subject: incident_kind,
        decision,
    })
}

pub(super) fn report(
    args: super::super::super::command::security::SecurityReadinessReportArgs,
) -> super::super::Outcome<super::Emission> {
    let super::super::super::command::security::SecurityReadinessReportArgs {
        decision,
        report_name,
        threat_model_refs,
        supply_chain_refs,
        drill_refs,
        redaction_audit_refs,
        boundary_suite_refs,
        incident_response_refs,
        unresolved_risk_refs,
        pilot_recommendation,
        diagnostics,
        out,
    } = args;
    Ok(super::Emission {
        value: molten::launch::security_readiness_report_value(&molten::launch::SecurityReadinessReportInput {
            decision: &decision,
            report_name: &report_name,
            threat_model_refs: &threat_model_refs,
            supply_chain_refs: &supply_chain_refs,
            drill_refs: &drill_refs,
            redaction_audit_refs: &redaction_audit_refs,
            boundary_suite_refs: &boundary_suite_refs,
            incident_response_refs: &incident_response_refs,
            unresolved_risk_refs: &unresolved_risk_refs,
            pilot_recommendation: &pilot_recommendation,
            diagnostics: &diagnostics,
        })?,
        out,
        kind: "security-readiness-report",
        subject: report_name,
        decision,
    })
}
