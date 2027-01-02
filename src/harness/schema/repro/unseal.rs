struct SealedRedaction {
    redaction_policy_ref: Option<String>,
    redaction_gate_ref: Option<String>,
    seal_index: usize,
    receipt_index: usize,
    checks_index: usize,
    has_redaction: bool,
}

pub(in super::super) fn parse_sealed_report_repro_bundle(
    bundle_value: &preserves::IOValue,
    bundle: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<super::super::model::ReproBundle> {
    let body = super::super::bundles::unpack::parse_report_body(bundle)?;
    super::super::bundles::sealing::require_report_artifact_refs(&body.artifact_refs, &body.report)?;
    let arity = bundle.fields_iter().count();
    let redaction = parse_sealed_redaction(bundle, &body, arity)?;
    let seal = super::super::bundles::sealing::parse_repro_seal(
        &bundle[redaction.seal_index],
        super::super::bundles::sealing::BundleExpectation {
            report_ref: &body.report_ref,
            suite_ref: &body.suite_ref,
            profile: &body.profile,
            replay_status: &body.replay_status,
        },
    )?;
    super::super::bundles::manifest::require_artifact_ref(
        &body.artifact_refs,
        crate::codec::FieldLabel("gate-receipt"),
        &seal.gate_receipt_ref,
    )?;
    let receipt_value = embedded_gate_receipt(bundle, redaction.receipt_index, &seal.gate_receipt_ref)?;
    let seal_checks = crate::codec::parse_pass_checks(
        &bundle[redaction.checks_index],
        "seal-checks",
        crate::codec::FieldLabel("repro seal"),
    )?;
    require_report_seal_checks(&seal_checks, redaction.has_redaction)?;
    debug_assert!(arity == 19 || arity == 21);
    debug_assert!(!seal.gate_receipt_ref.is_empty());
    sealed_report_bundle(bundle_value, body, seal, receipt_value, redaction)
}

fn parse_sealed_redaction(
    bundle: &preserves::Record<preserves::Value<preserves::IOValue>>,
    body: &super::super::bundles::unpack::ReportBundleBody,
    arity: usize,
) -> crate::failures::Result<SealedRedaction> {
    if arity != 21 {
        return Ok(SealedRedaction {
            redaction_policy_ref: None,
            redaction_gate_ref: None,
            seal_index: 16,
            receipt_index: 17,
            checks_index: 18,
            has_redaction: false,
        });
    }
    let redaction_policy_value = crate::codec::value_to_iovalue(&bundle[16]);
    let redaction_gate_value = crate::codec::value_to_iovalue(&bundle[17]);
    let (redaction_policy_ref, redaction_gate_ref) = super::super::filters::disclosure::validate_redaction_evidence(
        &body.report_value,
        &body.report,
        &redaction_policy_value,
        &redaction_gate_value,
    )?;
    super::super::bundles::manifest::require_artifact_ref(
        &body.artifact_refs,
        crate::codec::FieldLabel("redaction-policy"),
        &redaction_policy_ref,
    )?;
    super::super::bundles::manifest::require_artifact_ref(
        &body.artifact_refs,
        crate::codec::FieldLabel("redaction-gate"),
        &redaction_gate_ref,
    )?;
    debug_assert_eq!(arity, 21);
    debug_assert!(!redaction_gate_ref.is_empty());
    Ok(SealedRedaction {
        redaction_policy_ref: Some(redaction_policy_ref),
        redaction_gate_ref: Some(redaction_gate_ref),
        seal_index: 18,
        receipt_index: 19,
        checks_index: 20,
        has_redaction: true,
    })
}

fn embedded_gate_receipt(
    bundle: &preserves::Record<preserves::Value<preserves::IOValue>>,
    index: usize,
    expected_ref: &str,
) -> crate::failures::Result<preserves::IOValue> {
    let receipt_value = crate::codec::value_to_iovalue(&bundle[index]);
    let actual_gate_receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    if actual_gate_receipt_ref != expected_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "sealed repro bundle gate receipt ref mismatch: seal has {expected_ref}, embedded receipt hashes to {actual_gate_receipt_ref}"
        )));
    }
    Ok(receipt_value)
}

fn require_report_seal_checks(checks: &[String], has_redaction: bool) -> crate::failures::Result<()> {
    let ctx = crate::codec::FieldLabel("repro seal");
    for expected in [
        "sealed-report",
        "embedded-gate-receipt",
        "report-ref-binding",
        "suite-ref-binding",
        "actor-registry-binding",
        "effect-log-binding",
        "policy-gate-ref-binding",
        "capability-gate-ref-binding",
        "budget-gate-ref-binding",
    ] {
        crate::codec::require_check_name(checks, expected, ctx)?;
    }
    if has_redaction {
        crate::codec::require_check_name(checks, "redaction-preflight", ctx)?;
        crate::codec::require_check_name(checks, "redaction-gate-ref-binding", ctx)?;
        crate::codec::require_check_name(checks, "no-sensitive-markers", ctx)?;
    }
    debug_assert!(checks.len() >= 9);
    debug_assert!(!has_redaction || checks.len() >= 12);
    crate::codec::require_check_name(checks, "replay-metadata-binding", ctx)
}

fn sealed_report_bundle(
    bundle_value: &preserves::IOValue,
    body: super::super::bundles::unpack::ReportBundleBody,
    seal: super::super::bundles::sealing::ReproSeal,
    receipt_value: preserves::IOValue,
    redaction: SealedRedaction,
) -> crate::failures::Result<super::super::model::ReproBundle> {
    Ok(super::super::model::ReproBundle {
        bundle_ref: crate::codec::canonical_hash(bundle_value)?,
        kind: super::super::model::ReproBundleKind::Report,
        artifact_ref: body.report_ref,
        report_value: Some(body.report_value),
        failure_value: None,
        gate_receipt_ref: Some(seal.gate_receipt_ref),
        receipt_value: Some(receipt_value),
        redaction_policy_ref: redaction.redaction_policy_ref,
        redaction_gate_ref: redaction.redaction_gate_ref,
        export_profile: Some(super::super::model::ReproExportProfile::DenySensitive.as_str().to_string()),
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
        loss_classification: Some(
            super::super::model::ReproExportProfile::DenySensitive.loss_classification().to_string(),
        ),
        encrypted_refs: Vec::new(),
    })
}
