pub(in super::super) fn parse_failure_repro_bundle(
    bundle_value: &preserves::IOValue,
    bundle: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<super::super::model::ReproBundle> {
    let kind = super::super::model::fields::required_record_string(
        &bundle[1],
        "bundle-kind",
        crate::codec::FieldLabel("repro bundle kind"),
    )?;
    if kind != "failure" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "expected failure repro bundle kind, got {kind}"
        )));
    }
    super::super::bundles::manifest::validate_tool_record(&bundle[2])?;
    super::super::bundles::manifest::validate_sequence_record(
        &bundle[3],
        "command",
        crate::codec::FieldLabel("repro bundle command"),
    )?;
    super::super::bundles::manifest::validate_sequence_record(
        &bundle[4],
        "replay-instructions",
        crate::codec::FieldLabel("repro bundle replay instructions"),
    )?;
    let artifact_refs = super::super::bundles::manifest::parse_artifact_refs(&bundle[5])?;
    let failure_ref = super::super::model::fields::required_string(&bundle[6], "repro bundle failure ref")?;
    super::super::bundles::manifest::require_artifact_ref(
        &artifact_refs,
        crate::codec::FieldLabel("failure"),
        &failure_ref,
    )?;
    let failure_value = crate::codec::value_to_iovalue(&bundle[7]);
    let failure = super::super::trace::outcome::parse_failure(&failure_value)?;
    if failure.failure_ref != failure_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "failure repro bundle ref mismatch: bundle has {failure_ref}, embedded failure hashes to {}",
            failure.failure_ref
        )));
    }
    debug_assert_eq!(kind, "failure");
    debug_assert_eq!(failure.failure_ref, failure_ref);
    Ok(super::super::model::ReproBundle {
        bundle_ref: crate::codec::canonical_hash(bundle_value)?,
        kind: super::super::model::ReproBundleKind::Failure,
        artifact_ref: failure_ref,
        report_value: None,
        failure_value: Some(failure_value),
        gate_receipt_ref: None,
        receipt_value: None,
        redaction_policy_ref: None,
        redaction_gate_ref: None,
        export_profile: None,
        export_profile_ref: None,
        export_profile_value: None,
        source_report_ref: None,
        source_suite_ref: None,
        redaction_transform_manifest_ref: None,
        redaction_transform_manifest_value: None,
        redaction_transform_receipt_ref: None,
        redaction_transform_receipt_value: None,
        private_bundle_profile_ref: None,
        private_bundle_profile_value: None,
        loss_classification: Some("diagnostic-only".to_string()),
        encrypted_refs: Vec::new(),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) struct ReproSeal {
    pub(in super::super) gate_receipt_ref: String,
}

#[derive(Clone, Copy)]
pub(in super::super) struct BundleExpectation<'a> {
    pub(in super::super) report_ref: &'a str,
    pub(in super::super) suite_ref: &'a str,
    pub(in super::super) profile: &'a str,
    pub(in super::super) replay_status: &'a str,
}

pub(in super::super) fn parse_repro_seal(
    value: &preserves::Value<preserves::IOValue>,
    expected: BundleExpectation<'_>,
) -> crate::failures::Result<ReproSeal> {
    let value = crate::codec::value_to_iovalue(value);
    let seal = super::super::model::fields::simple_record(&value, "repro-seal", 7)?;
    let schema = super::super::model::fields::required_string(&seal[0], "repro seal schema")?;
    if schema != crate::codec::HARNESS_REPRO_SEAL_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported repro seal schema {schema}; expected {}",
            crate::codec::HARNESS_REPRO_SEAL_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &seal[1],
        "decision",
        crate::codec::FieldLabel("repro seal decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!("unsupported repro seal decision {decision}")));
    }
    let gate_receipt_ref = super::super::model::fields::required_record_hash(
        &seal[2],
        "gate-receipt-ref",
        crate::codec::FieldLabel("repro seal gate receipt ref"),
    )?;
    let sealed_report_ref = super::super::model::fields::required_record_hash(
        &seal[3],
        "report-ref",
        crate::codec::FieldLabel("repro seal report ref"),
    )?;
    if sealed_report_ref != expected.report_ref {
        return Err(crate::failures::Failure::invalid_harness(
            "repro seal report ref does not match bundle report ref",
        ));
    }
    let sealed_suite_ref = super::super::model::fields::required_record_hash(
        &seal[4],
        "suite-ref",
        crate::codec::FieldLabel("repro seal suite ref"),
    )?;
    if sealed_suite_ref != expected.suite_ref {
        return Err(crate::failures::Failure::invalid_harness("repro seal suite ref does not match bundle suite ref"));
    }
    let sealed_profile = super::super::model::fields::required_record_string(
        &seal[5],
        "profile",
        crate::codec::FieldLabel("repro seal profile"),
    )?;
    if sealed_profile != expected.profile {
        return Err(crate::failures::Failure::invalid_harness("repro seal profile does not match bundle profile"));
    }
    let sealed_replay_status = super::super::model::fields::required_record_string(
        &seal[6],
        "replay-status",
        crate::codec::FieldLabel("repro seal replay status"),
    )?;
    if sealed_replay_status != expected.replay_status {
        return Err(crate::failures::Failure::invalid_harness(
            "repro seal replay status does not match bundle replay status",
        ));
    }
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(sealed_report_ref, expected.report_ref);
    Ok(ReproSeal { gate_receipt_ref })
}

pub(in super::super) struct ReproReportMatchInput<'a> {
    pub(in super::super) report: &'a super::super::model::Report,
    pub(in super::super) report_ref: &'a str,
    pub(in super::super) suite_ref: &'a str,
    pub(in super::super) initial_state_hash: &'a str,
    pub(in super::super) final_state_hash: &'a str,
    pub(in super::super) replay_status: &'a str,
    pub(in super::super) profile: &'a str,
    pub(in super::super) actors: &'a [super::super::model::ActorDecl],
    pub(in super::super) effect_log: &'a [super::super::model::observed::EffectLogEntry],
    pub(in super::super) suite_value: &'a preserves::IOValue,
}

pub(in super::super) fn require_report_artifact_refs(
    refs: &[(String, String)],
    report: &super::super::model::Report,
) -> crate::failures::Result<()> {
    for (kind, artifact_ref) in super::super::bundles::manifest::report_artifact_refs(report, None, None)? {
        super::super::bundles::manifest::require_artifact_ref(refs, crate::codec::FieldLabel(&kind), &artifact_ref)?;
    }
    Ok(())
}

pub(in super::super) fn require_repro_report_matches(input: &ReproReportMatchInput<'_>) -> crate::failures::Result<()> {
    if input.report.report_ref != input.report_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "repro bundle report ref mismatch: bundle has {}, embedded report hashes to {}",
            input.report_ref, input.report.report_ref
        )));
    }
    if input.report.suite_ref != input.suite_ref {
        return Err(crate::failures::Failure::invalid_harness("repro bundle suite ref does not match embedded report"));
    }
    if input.report.initial_state_hash != input.initial_state_hash
        || input.report.final_state_hash != input.final_state_hash
    {
        return Err(crate::failures::Failure::invalid_harness("repro bundle state refs do not match embedded report"));
    }
    if input.report.replay_status != input.replay_status || input.report.profile != input.profile {
        return Err(crate::failures::Failure::invalid_harness(
            "repro bundle replay/profile metadata does not match embedded report",
        ));
    }
    if input.report.actors != input.actors {
        return Err(crate::failures::Failure::invalid_harness(
            "repro bundle actor registry does not match embedded report",
        ));
    }
    if input.report.effect_log != input.effect_log {
        return Err(crate::failures::Failure::invalid_harness(
            "repro bundle effect log does not match embedded report",
        ));
    }
    if &input.report.suite_value != input.suite_value {
        return Err(crate::failures::Failure::invalid_harness(
            "repro bundle suite value does not match embedded report",
        ));
    }
    debug_assert_eq!(input.report.report_ref, input.report_ref);
    debug_assert_eq!(input.report.suite_ref, input.suite_ref);
    Ok(())
}

pub(in super::super) fn repro_seal_value(
    report: &super::super::model::Report,
    gate_receipt_ref: &str,
) -> preserves::IOValue {
    crate::codec::record("repro-seal", vec![
        crate::codec::string(crate::codec::HARNESS_REPRO_SEAL_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("gate-receipt-ref", vec![crate::codec::string(gate_receipt_ref)]),
        crate::codec::record("report-ref", vec![crate::codec::string(&report.report_ref)]),
        crate::codec::record("suite-ref", vec![crate::codec::string(&report.suite_ref)]),
        crate::codec::record("profile", vec![crate::codec::string(&report.profile)]),
        crate::codec::record("replay-status", vec![crate::codec::string(&report.replay_status)]),
    ])
}

pub(in super::super) fn sealed_repro_checks_value() -> preserves::IOValue {
    crate::codec::checks_value_with_label("seal-checks", &[
        "sealed-report",
        "embedded-gate-receipt",
        "report-ref-binding",
        "suite-ref-binding",
        "actor-registry-binding",
        "effect-log-binding",
        "policy-gate-ref-binding",
        "capability-gate-ref-binding",
        "budget-gate-ref-binding",
        "redaction-preflight",
        "redaction-gate-ref-binding",
        "no-sensitive-markers",
        "replay-metadata-binding",
    ])
}
