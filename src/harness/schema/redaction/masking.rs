use preserves::ValueImpl;

pub struct ProfiledTransformOutput {
    pub(in super::super) report_value: preserves::IOValue,
    pub(in super::super) manifest_ref: String,
    pub(in super::super) manifest_value: preserves::IOValue,
    pub(in super::super) receipt_ref: String,
    pub(in super::super) receipt_value: preserves::IOValue,
    pub(in super::super) encrypted_refs: Vec<String>,
}

pub(in super::super) struct RedactionTransformState {
    profile: super::super::model::ReproExportProfile,
    policy_ref: String,
    marker_refs: Vec<String>,
    marker_entries: Vec<RedactionManifestEntry>,
    encrypted_refs: Vec<String>,
}

pub(in super::super) struct RedactionManifestEntry {
    pub(in super::super) path: String,
    pub(in super::super) reason: String,
    pub(in super::super) commitment_ref: String,
    pub(in super::super) marker_ref: Option<String>,
    pub(in super::super) encrypted_ref: Option<String>,
}

pub(in super::super) fn redacted_report_for_profile(
    report_value: &preserves::IOValue,
    report: &super::super::model::Report,
    profile: super::super::model::ReproExportProfile,
    policy_ref: &str,
) -> crate::failures::Result<ProfiledTransformOutput> {
    let mut state = RedactionTransformState {
        profile,
        policy_ref: policy_ref.to_string(),
        marker_refs: Vec::new(),
        marker_entries: Vec::new(),
        encrypted_refs: Vec::new(),
    };
    let redacted_report_value = rebind_report_suite_ref(&transform_sensitive_value(report_value, "/", &mut state)?)?;
    state.marker_refs.sort();
    state.marker_refs.dedup();
    state.encrypted_refs.sort();
    state.encrypted_refs.dedup();
    let redacted_report = super::super::trace::reading::parse_report(&redacted_report_value)?;
    super::super::filters::audience::validate_profiled_output(&redacted_report_value, profile)?;
    let manifest_value = super::super::filters::ledgering::redaction_transform_manifest_value(
        report,
        &redacted_report,
        profile,
        &state.marker_entries,
        &state.encrypted_refs,
    );
    let manifest_ref = crate::codec::canonical_hash(&manifest_value)?;
    let receipt_value = super::super::filters::ledgering::redaction_transform_receipt_value(
        &super::super::filters::ledgering::RedactionTransformReceiptInput {
            source_report_ref: &report.report_ref,
            source_suite_ref: &report.suite_ref,
            policy_ref,
            profile,
            manifest_ref: &manifest_ref,
            output_bundle_ref: &redacted_report.report_ref,
            marker_refs: &state.marker_refs,
            encrypted_refs: &state.encrypted_refs,
        },
    )?;
    let receipt_ref = crate::codec::canonical_hash(&receipt_value)?;
    debug_assert!(!manifest_ref.is_empty());
    debug_assert!(!receipt_ref.is_empty());
    Ok(ProfiledTransformOutput {
        report_value: redacted_report_value,
        manifest_ref,
        manifest_value,
        receipt_ref,
        receipt_value,
        encrypted_refs: state.encrypted_refs,
    })
}

fn rebind_report_suite_ref(report_value: &preserves::IOValue) -> crate::failures::Result<preserves::IOValue> {
    let report = super::super::model::fields::simple_record(report_value, "harness-report-v1", 17)
        .or_else(|_| super::super::model::fields::simple_record(report_value, "harness-report-v1", 16))
        .or_else(|_| super::super::model::fields::simple_record(report_value, "harness-report-v1", 15))
        .or_else(|_| super::super::model::fields::simple_record(report_value, "harness-report-v1", 14))
        .or_else(|_| super::super::model::fields::simple_record(report_value, "harness-report-v1", 13))?;
    let suite_value = crate::codec::value_to_iovalue(&report[8]);
    let suite_ref = crate::codec::canonical_hash(&suite_value)?;
    let field_count = report.fields_iter().count();
    let mut fields = Vec::with_capacity(field_count);
    for (index, field) in report.fields_iter().enumerate() {
        if index == 5 {
            fields.push(crate::codec::string(&suite_ref));
        } else {
            fields.push(crate::codec::value_to_iovalue(field));
        }
    }
    Ok(crate::codec::record("harness-report-v1", fields))
}

fn transform_sensitive_value(
    value: &preserves::IOValue,
    path: &str,
    state: &mut RedactionTransformState,
) -> crate::failures::Result<preserves::IOValue> {
    super::super::filters::scrub::RedactionTraversal::new(state).run(value, path)
}

#[derive(Clone, Copy)]
pub(in super::super) struct SensitiveLocation<'a> {
    pub(in super::super) label: &'a str,
    pub(in super::super) path: &'a str,
}

pub(in super::super) fn transform_sensitive_record(
    value: &preserves::IOValue,
    location: SensitiveLocation<'_>,
    state: &mut RedactionTransformState,
) -> crate::failures::Result<preserves::IOValue> {
    if location.label == "encrypted-ref" {
        return Err(crate::failures::Failure::invalid_harness(
            "malformed encrypted-ref marker cannot be accepted into a repro export profile",
        ));
    }
    if location.label == "encrypted-ref-v1" {
        let encrypted = crate::vault::parse_encrypted_ref(value)?;
        if state.profile != super::super::model::ReproExportProfile::EncryptedPrivate {
            return redaction_marker_for_value(value, location, state);
        }
        state.encrypted_refs.push(encrypted.encrypted_ref);
        return Ok(value.clone());
    }
    debug_assert_ne!(location.label, "encrypted-ref");
    debug_assert_ne!(location.label, "encrypted-ref-v1");
    match state.profile {
        super::super::model::ReproExportProfile::DenySensitive => {
            Err(crate::failures::Failure::invalid_harness(format!(
                "redaction preflight found sensitive marker {}; sealed pass repro bundles require explicit redaction before export",
                location.label
            )))
        }
        super::super::model::ReproExportProfile::RedactedDiagnostic => {
            redaction_marker_for_value(value, location, state)
        }
        super::super::model::ReproExportProfile::EncryptedPrivate => encrypted_ref_for_value(value, location, state),
    }
}

fn redaction_marker_for_value(
    value: &preserves::IOValue,
    location: SensitiveLocation<'_>,
    state: &mut RedactionTransformState,
) -> crate::failures::Result<preserves::IOValue> {
    let (label, path) = (location.label, location.path);
    let commitment_ref = crate::codec::canonical_hash(value)?;
    let path_ref = crate::codec::canonical_hash(&crate::codec::string(path))?;
    let receipt_ref = crate::codec::canonical_hash(&crate::codec::record("redaction-marker-seed", vec![
        crate::codec::string(&commitment_ref),
        crate::codec::string(&path_ref),
        crate::codec::string(&state.policy_ref),
    ]))?;
    let marker_value = crate::vault::redaction_marker_value(&crate::vault::RedactionMarkerInput {
        reason: label.to_string(),
        commitment_ref: commitment_ref.clone(),
        schema_ref: crate::codec::canonical_hash(&crate::codec::string(label))?,
        path_ref,
        policy_refs: vec![state.policy_ref.clone()],
        receipt_ref,
    })?;
    let marker = crate::vault::parse_redaction_marker(&marker_value)?;
    state.marker_refs.push(marker.marker_ref.clone());
    state.marker_entries.push(RedactionManifestEntry {
        path: path.to_string(),
        reason: label.to_string(),
        commitment_ref,
        marker_ref: Some(marker.marker_ref),
        encrypted_ref: None,
    });
    debug_assert!(!state.marker_refs.is_empty());
    debug_assert!(!state.marker_entries.is_empty());
    Ok(marker_value)
}

fn encrypted_ref_for_value(
    value: &preserves::IOValue,
    location: SensitiveLocation<'_>,
    state: &mut RedactionTransformState,
) -> crate::failures::Result<preserves::IOValue> {
    let (label, path) = (location.label, location.path);
    let commitment_ref = crate::codec::canonical_hash(value)?;
    let ciphertext_ref = crate::codec::canonical_hash(&crate::codec::record("encrypted-redaction-ciphertext", vec![
        crate::codec::string(&commitment_ref),
        crate::codec::string(path),
    ]))?;
    let encrypted_value = crate::vault::encrypted_ref_value(&crate::vault::EncryptedRefInput {
        ciphertext_ref,
        commitment_ref: commitment_ref.clone(),
        encryption_ref: crate::codec::canonical_hash(&super::super::filters::audience::repro_export_profile_value(
            state.profile,
        ))?,
        schema_ref: crate::codec::canonical_hash(&crate::codec::string(label))?,
        policy_refs: vec![state.policy_ref.clone()],
        evidence_refs: vec![crate::codec::canonical_hash(&crate::codec::string(path))?],
    })?;
    let encrypted = crate::vault::parse_encrypted_ref(&encrypted_value)?;
    state.encrypted_refs.push(encrypted.encrypted_ref.clone());
    state.marker_entries.push(RedactionManifestEntry {
        path: path.to_string(),
        reason: label.to_string(),
        commitment_ref,
        marker_ref: None,
        encrypted_ref: Some(encrypted.encrypted_ref),
    });
    debug_assert!(!state.encrypted_refs.is_empty());
    debug_assert!(!state.marker_entries.is_empty());
    Ok(encrypted_value)
}

pub(in super::super) fn record_label_string(value: &preserves::IOValue) -> Option<String> {
    if !value.is_record() {
        return None;
    }
    value.label().as_symbol().map(std::borrow::Cow::into_owned)
}
