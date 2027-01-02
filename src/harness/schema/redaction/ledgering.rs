pub(in super::super) struct RedactionTransformReceiptInput<'a> {
    pub(in super::super) source_report_ref: &'a str,
    pub(in super::super) source_suite_ref: &'a str,
    pub(in super::super) policy_ref: &'a str,
    pub(in super::super) profile: super::super::model::ReproExportProfile,
    pub(in super::super) manifest_ref: &'a str,
    pub(in super::super) output_bundle_ref: &'a str,
    pub(in super::super) marker_refs: &'a [String],
    pub(in super::super) encrypted_refs: &'a [String],
}

pub(in super::super) struct RedactionTransformReceiptEvidence {
    pub(in super::super) receipt_ref: String,
    pub(in super::super) source_report_ref: String,
    pub(in super::super) source_suite_ref: String,
    pub(in super::super) policy_ref: String,
    pub(in super::super) profile: super::super::model::ReproExportProfile,
    pub(in super::super) manifest_ref: String,
    pub(in super::super) output_bundle_ref: String,
    pub(in super::super) loss_classification: String,
    pub(in super::super) marker_refs: Vec<String>,
    pub(in super::super) encrypted_refs: Vec<String>,
    pub(in super::super) value: preserves::IOValue,
}

pub(in super::super) fn redaction_transform_manifest_value(
    source_report: &super::super::model::Report,
    output_report: &super::super::model::Report,
    profile: super::super::model::ReproExportProfile,
    entries: &[super::super::filters::masking::RedactionManifestEntry],
    encrypted_refs: &[String],
) -> preserves::IOValue {
    crate::codec::record("redaction-transform-manifest-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REDACTION_TRANSFORM_MANIFEST_SCHEMA),
        crate::codec::record("source-report", vec![crate::codec::string(&source_report.report_ref)]),
        crate::codec::record("source-suite", vec![crate::codec::string(&source_report.suite_ref)]),
        crate::codec::record("output-report", vec![crate::codec::string(&output_report.report_ref)]),
        crate::codec::record("output-suite", vec![crate::codec::string(&output_report.suite_ref)]),
        crate::codec::record("profile", vec![crate::codec::string(profile.as_str())]),
        crate::codec::record("markers", vec![crate::codec::sequence(
            entries
                .iter()
                .map(|entry| {
                    crate::codec::record("redaction", vec![
                        crate::codec::string(&entry.path),
                        crate::codec::string(&entry.reason),
                        crate::codec::string(&entry.commitment_ref),
                        optional_ref_value(entry.marker_ref.as_deref()),
                        optional_ref_value(entry.encrypted_ref.as_deref()),
                    ])
                })
                .collect(),
        )]),
        crate::codec::record("encrypted-refs", vec![refs_sequence(encrypted_refs)]),
        checks_value_for_names(&[
            "source-report-bound",
            "output-report-bound",
            "deterministic-traversal-order",
            "marker-coverage-manifest",
            "encrypted-ref-inventory",
        ]),
    ])
}

pub(in super::super) fn redaction_transform_receipt_value(
    input: &RedactionTransformReceiptInput<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("redaction-transform-receipt-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REDACTION_TRANSFORM_RECEIPT_SCHEMA),
        crate::codec::record("decision", vec![crate::codec::string("pass")]),
        crate::codec::record("source-report", vec![crate::codec::string(input.source_report_ref)]),
        crate::codec::record("source-suite", vec![crate::codec::string(input.source_suite_ref)]),
        crate::codec::record("policy", vec![crate::codec::string(input.policy_ref)]),
        crate::codec::record("profile", vec![crate::codec::string(input.profile.as_str())]),
        crate::codec::record("transform-manifest", vec![crate::codec::string(input.manifest_ref)]),
        crate::codec::record("output-bundle", vec![crate::codec::string(input.output_bundle_ref)]),
        crate::codec::record("loss-classification", vec![crate::codec::string(input.profile.loss_classification())]),
        crate::codec::record("markers", vec![refs_sequence(input.marker_refs)]),
        crate::codec::record("encrypted-refs", vec![refs_sequence(input.encrypted_refs)]),
        checks_value_for_names(&redaction_transform_check_names(input.profile)),
    ]))
}

struct RedactionTransformHeader {
    source_report_ref: String,
    source_suite_ref: String,
    policy_ref: String,
    profile: super::super::model::ReproExportProfile,
}

fn parse_redaction_transform_header(
    receipt: &preserves::Record<preserves::Value<preserves::IOValue>>,
) -> crate::failures::Result<RedactionTransformHeader> {
    let schema = super::super::model::fields::required_string(&receipt[0], "redaction transform schema")?;
    if schema != crate::codec::HARNESS_REDACTION_TRANSFORM_RECEIPT_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported redaction transform schema {schema}; expected {}",
            crate::codec::HARNESS_REDACTION_TRANSFORM_RECEIPT_SCHEMA
        )));
    }
    let decision = super::super::model::fields::required_record_string(
        &receipt[1],
        "decision",
        crate::codec::FieldLabel("redaction transform decision"),
    )?;
    if decision != "pass" {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported redaction transform decision {decision}"
        )));
    }
    let source_report_ref = super::super::model::fields::required_record_hash(
        &receipt[2],
        "source-report",
        crate::codec::FieldLabel("redaction source report"),
    )?;
    let source_suite_ref = super::super::model::fields::required_record_hash(
        &receipt[3],
        "source-suite",
        crate::codec::FieldLabel("redaction source suite"),
    )?;
    let policy_ref = super::super::model::fields::required_record_hash(
        &receipt[4],
        "policy",
        crate::codec::FieldLabel("redaction policy"),
    )?;
    let profile_name = super::super::model::fields::required_record_string(
        &receipt[5],
        "profile",
        crate::codec::FieldLabel("redaction profile"),
    )?;
    let profile = super::super::model::ReproExportProfile::parse(&profile_name)?;
    debug_assert_eq!(decision, "pass");
    debug_assert_eq!(profile_name, profile.as_str());
    Ok(RedactionTransformHeader {
        source_report_ref,
        source_suite_ref,
        policy_ref,
        profile,
    })
}

pub(in super::super) fn parse_redaction_transform_receipt(
    value: &preserves::IOValue,
) -> crate::failures::Result<RedactionTransformReceiptEvidence> {
    let receipt = super::super::model::fields::simple_record(value, "redaction-transform-receipt-v1", 12)?;
    let header = parse_redaction_transform_header(&receipt)?;
    let manifest_ref = super::super::model::fields::required_record_hash(
        &receipt[6],
        "transform-manifest",
        crate::codec::FieldLabel("redaction transform manifest"),
    )?;
    let output_bundle_ref = super::super::model::fields::required_record_hash(
        &receipt[7],
        "output-bundle",
        crate::codec::FieldLabel("redaction output bundle"),
    )?;
    let loss_classification = super::super::model::fields::required_record_string(
        &receipt[8],
        "loss-classification",
        crate::codec::FieldLabel("redaction loss classification"),
    )?;
    if loss_classification != header.profile.loss_classification() {
        return Err(crate::failures::Failure::invalid_harness(
            "redaction transform loss classification is not canonical",
        ));
    }
    let marker_refs = super::super::model::fields::required_record_hash_sequence(
        &receipt[9],
        "markers",
        crate::codec::FieldLabel("redaction marker refs"),
    )?;
    let encrypted_refs = super::super::model::fields::required_record_hash_sequence(
        &receipt[10],
        "encrypted-refs",
        crate::codec::FieldLabel("redaction encrypted refs"),
    )?;
    let checks = crate::codec::parse_pass_checks(&receipt[11], "checks", crate::codec::FieldLabel("redaction gate"))?;
    for check in redaction_transform_check_names(header.profile) {
        super::super::filters::disclosure::require_redaction_check(&checks, check)?;
    }
    debug_assert_eq!(loss_classification, header.profile.loss_classification());
    debug_assert!(!manifest_ref.is_empty());
    Ok(RedactionTransformReceiptEvidence {
        receipt_ref: crate::codec::canonical_hash(value)?,
        source_report_ref: header.source_report_ref,
        source_suite_ref: header.source_suite_ref,
        policy_ref: header.policy_ref,
        profile: header.profile,
        manifest_ref,
        output_bundle_ref,
        loss_classification,
        marker_refs,
        encrypted_refs,
        value: value.clone(),
    })
}

fn refs_sequence(refs: &[String]) -> preserves::IOValue {
    crate::codec::sequence(refs.iter().map(crate::codec::string).collect())
}

fn optional_ref_value(reference: Option<&str>) -> preserves::IOValue {
    crate::codec::optional_ref_value(reference)
}

pub(in super::super) fn checks_value_for_names(names: &[&str]) -> preserves::IOValue {
    crate::codec::record("checks", vec![crate::codec::sequence(
        names
            .iter()
            .map(|name| crate::codec::record("check", vec![crate::codec::string(*name), crate::codec::string("pass")]))
            .collect(),
    )])
}

fn redaction_transform_check_names(profile: super::super::model::ReproExportProfile) -> Vec<&'static str> {
    let mut checks = vec![
        "source-report-ref-bound",
        "source-suite-ref-bound",
        "policy-ref-bound",
        "profile-ref-bound",
        "transform-manifest-bound",
        "output-bundle-ref-bound",
        "marker-coverage",
        "deterministic-traversal-order",
        "forbidden-cleartext-absent",
    ];
    match profile {
        super::super::model::ReproExportProfile::DenySensitive => checks.push("gate-preserving"),
        super::super::model::ReproExportProfile::RedactedDiagnostic => checks.push("diagnostic-only"),
        super::super::model::ReproExportProfile::EncryptedPrivate => {
            checks.push("requires-reveal");
            checks.push("encrypted-ref-validation");
        }
    }
    debug_assert!(checks.len() >= 10);
    debug_assert!(checks.len() <= 11);
    checks
}
