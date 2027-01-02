use preserves::ValueImpl;

const MAX_REDACTION_MARKER_REFS: usize = 100_000;

const MAX_REDACTION_ENCRYPTED_REFS: usize = 100_000;

const _: () = assert!(MAX_REDACTION_MARKER_REFS <= 1_000_000);

const _: () = assert!(MAX_REDACTION_ENCRYPTED_REFS <= 1_000_000);

#[derive(Clone, Copy)]
pub(in super::super) struct SourceBindingRefs<'a> {
    pub(in super::super) report_ref: &'a str,
    pub(in super::super) suite_ref: &'a str,
}

pub(in super::super) fn validate_redaction_transform_manifest(
    value: &preserves::IOValue,
    source: SourceBindingRefs<'_>,
    report: &super::super::model::Report,
    profile: super::super::model::ReproExportProfile,
) -> crate::failures::Result<()> {
    let manifest = super::super::model::fields::simple_record(value, "redaction-transform-manifest-v1", 9)?;
    let schema = super::super::model::fields::required_string(&manifest[0], "redaction transform manifest schema")?;
    if schema != crate::codec::HARNESS_REDACTION_TRANSFORM_MANIFEST_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported redaction transform manifest schema {schema}; expected {}",
            crate::codec::HARNESS_REDACTION_TRANSFORM_MANIFEST_SCHEMA
        )));
    }
    let manifest_source_report = super::super::model::fields::required_record_hash(
        &manifest[1],
        "source-report",
        crate::codec::FieldLabel("manifest source report"),
    )?;
    let manifest_source_suite = super::super::model::fields::required_record_hash(
        &manifest[2],
        "source-suite",
        crate::codec::FieldLabel("manifest source suite"),
    )?;
    let manifest_output_report = super::super::model::fields::required_record_hash(
        &manifest[3],
        "output-report",
        crate::codec::FieldLabel("manifest output report"),
    )?;
    let manifest_output_suite = super::super::model::fields::required_record_hash(
        &manifest[4],
        "output-suite",
        crate::codec::FieldLabel("manifest output suite"),
    )?;
    let manifest_profile = super::super::model::fields::required_record_string(
        &manifest[5],
        "profile",
        crate::codec::FieldLabel("manifest profile"),
    )?;
    let is_source_match = manifest_source_report == source.report_ref && manifest_source_suite == source.suite_ref;
    let is_output_match = manifest_output_report == report.report_ref
        && manifest_output_suite == report.suite_ref
        && manifest_profile == profile.as_str();
    if !is_source_match || !is_output_match {
        return Err(crate::failures::Failure::invalid_harness("redaction transform manifest binding mismatch"));
    }
    super::super::bundles::manifest::validate_sequence_record(
        &manifest[6],
        "markers",
        crate::codec::FieldLabel("redaction transform manifest markers"),
    )?;
    let manifest_encrypted_refs = super::super::model::fields::required_record_hash_sequence(
        &manifest[7],
        "encrypted-refs",
        crate::codec::FieldLabel("manifest encrypted refs"),
    )?;
    if profile == super::super::model::ReproExportProfile::EncryptedPrivate && manifest_encrypted_refs.is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "encrypted-private repro bundle transform manifest missing encrypted refs",
        ));
    }
    let checks = crate::codec::parse_pass_checks(&manifest[8], "checks", crate::codec::FieldLabel("redaction gate"))?;
    super::super::filters::disclosure::require_redaction_check(&checks, "source-report-bound")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "output-report-bound")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "deterministic-traversal-order")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "marker-coverage-manifest")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "encrypted-ref-inventory")?;
    Ok(())
}

pub(in super::super) fn collect_redaction_marker_refs(
    value: &preserves::IOValue,
) -> crate::failures::Result<Vec<String>> {
    let mut refs = Vec::with_capacity(8);
    let mut stack = vec![value.clone()];
    while let Some(current) = stack.pop() {
        if current.collect_simple_record("redaction-marker-v1", None).is_some() {
            super::super::filters::scrub::ensure_redaction_bound(
                refs.len().saturating_add(1),
                super::super::filters::scrub::BoundCap(MAX_REDACTION_MARKER_REFS),
                "redaction marker refs",
            )?;
            refs.push(crate::vault::parse_redaction_marker(&current)?.marker_ref);
            continue;
        }
        match current.value_class() {
            preserves::ValueClass::Atomic(_) | preserves::ValueClass::Embedded => {}
            preserves::ValueClass::Compound(preserves::CompoundClass::Record)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Sequence)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Set) => {
                for child in current.iter() {
                    stack.push(crate::codec::value_to_iovalue(&child));
                }
            }
            preserves::ValueClass::Compound(preserves::CompoundClass::Dictionary) => {
                for (key, value) in current.entries() {
                    stack.push(crate::codec::value_to_iovalue(&key));
                    stack.push(crate::codec::value_to_iovalue(&value));
                }
            }
        }
    }
    refs.sort();
    refs.dedup();
    Ok(refs)
}

pub(in super::super) struct ReproExportProfileEvidence {
    pub(in super::super) profile: super::super::model::ReproExportProfile,
    pub(in super::super) profile_ref: String,
    pub(in super::super) loss_classification: String,
    pub(in super::super) is_gate_preserving: bool,
    pub(in super::super) requires_reveal: bool,
}

pub(in super::super) fn repro_export_profile_value(
    profile: super::super::model::ReproExportProfile,
) -> preserves::IOValue {
    crate::codec::record("repro-export-profile-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REDACTION_PROFILE_SCHEMA),
        crate::codec::record("name", vec![crate::codec::string(profile.as_str())]),
        crate::codec::record("loss-classification", vec![crate::codec::string(profile.loss_classification())]),
        crate::codec::record("gate-preserving", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            profile.is_gate_preserving(),
        ))]),
        crate::codec::record("requires-reveal", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(
            profile.requires_reveal(),
        ))]),
        super::super::filters::ledgering::checks_value_for_names(&[
            "explicit-export-profile",
            "loss-classification-bound",
            "gate-preserving-bound",
            "reveal-requirement-bound",
        ]),
    ])
}

pub(in super::super) fn parse_repro_export_profile(
    value: &preserves::IOValue,
) -> crate::failures::Result<ReproExportProfileEvidence> {
    let profile_value = super::super::model::fields::simple_record(value, "repro-export-profile-v1", 6)?;
    let schema = super::super::model::fields::required_string(&profile_value[0], "repro export profile schema")?;
    if schema != crate::codec::HARNESS_REDACTION_PROFILE_SCHEMA {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "unsupported repro export profile schema {schema}; expected {}",
            crate::codec::HARNESS_REDACTION_PROFILE_SCHEMA
        )));
    }
    let name = super::super::model::fields::required_record_string(
        &profile_value[1],
        "name",
        crate::codec::FieldLabel("repro export profile name"),
    )?;
    let profile = super::super::model::ReproExportProfile::parse(&name)?;
    let loss_classification = super::super::model::fields::required_record_string(
        &profile_value[2],
        "loss-classification",
        crate::codec::FieldLabel("repro export loss classification"),
    )?;
    if loss_classification != profile.loss_classification() {
        return Err(crate::failures::Failure::invalid_harness(
            "repro export profile loss classification is not canonical",
        ));
    }
    let is_gate_preserving = super::super::model::fields::required_record_bool(
        &profile_value[3],
        "gate-preserving",
        crate::codec::FieldLabel("repro export gate preserving flag"),
    )?;
    if is_gate_preserving != profile.is_gate_preserving() {
        return Err(crate::failures::Failure::invalid_harness("repro export gate-preserving flag is not canonical"));
    }
    let is_requires_reveal = super::super::model::fields::required_record_bool(
        &profile_value[4],
        "requires-reveal",
        crate::codec::FieldLabel("repro export reveal flag"),
    )?;
    if is_requires_reveal != profile.requires_reveal() {
        return Err(crate::failures::Failure::invalid_harness("repro export reveal flag is not canonical"));
    }
    let checks =
        crate::codec::parse_pass_checks(&profile_value[5], "checks", crate::codec::FieldLabel("redaction gate"))?;
    super::super::filters::disclosure::require_redaction_check(&checks, "explicit-export-profile")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "loss-classification-bound")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "gate-preserving-bound")?;
    super::super::filters::disclosure::require_redaction_check(&checks, "reveal-requirement-bound")?;
    Ok(ReproExportProfileEvidence {
        profile,
        profile_ref: crate::codec::canonical_hash(value)?,
        loss_classification,
        is_gate_preserving,
        requires_reveal: is_requires_reveal,
    })
}

pub(in super::super) fn profiled_repro_checks_value(
    profile: super::super::model::ReproExportProfile,
) -> preserves::IOValue {
    let mut checks = vec![
        "profile-schema",
        "redaction-transform-receipt",
        "transform-manifest-bound",
        "source-report-ref-binding",
        "output-report-ref-binding",
        "no-forbidden-cleartext",
    ];
    match profile {
        super::super::model::ReproExportProfile::DenySensitive => checks.push("gate-preserving"),
        super::super::model::ReproExportProfile::RedactedDiagnostic => checks.push("diagnostic-only"),
        super::super::model::ReproExportProfile::EncryptedPrivate => {
            checks.push("requires-reveal");
            checks.push("encrypted-ref-validation");
        }
    }
    crate::codec::record("seal-checks", vec![crate::codec::sequence(
        checks
            .as_slice()
            .iter()
            .map(|name| crate::codec::record("check", vec![crate::codec::string(*name), crate::codec::string("pass")]))
            .collect(),
    )])
}

pub(in super::super) fn validate_profiled_output(
    value: &preserves::IOValue,
    profile: super::super::model::ReproExportProfile,
) -> crate::failures::Result<Vec<String>> {
    let mut encrypted_refs = Vec::with_capacity(8);
    let mut stack = vec![value.clone()];
    while let Some(current) = stack.pop() {
        if current.is_record() {
            if let Some(label) = current.label().as_symbol() {
                match label.as_ref() {
                    "secret" | "confidential" | "credential" | "private" | "secret-ref-v1" => {
                        return Err(crate::failures::Failure::invalid_harness(format!(
                            "redaction transform missed sensitive marker {label}"
                        )));
                    }
                    "encrypted-ref" => {
                        return Err(crate::failures::Failure::invalid_harness(
                            "malformed encrypted-ref marker in redacted repro bundle",
                        ));
                    }
                    "encrypted-ref-v1" if profile != super::super::model::ReproExportProfile::EncryptedPrivate => {
                        return Err(crate::failures::Failure::invalid_harness(
                            "encrypted refs are allowed only in encrypted-private repro bundles",
                        ));
                    }
                    "encrypted-ref-v1" => {
                        let encrypted = crate::vault::parse_encrypted_ref(&current)?;
                        super::super::filters::scrub::ensure_redaction_bound(
                            encrypted_refs.len().saturating_add(1),
                            super::super::filters::scrub::BoundCap(MAX_REDACTION_ENCRYPTED_REFS),
                            "redaction encrypted refs",
                        )?;
                        encrypted_refs.push(encrypted.encrypted_ref);
                        continue;
                    }
                    _ => {}
                }
            }
            stack.push(crate::codec::value_to_iovalue(&current.label()));
        }
        match current.value_class() {
            preserves::ValueClass::Atomic(_) | preserves::ValueClass::Embedded => {}
            preserves::ValueClass::Compound(preserves::CompoundClass::Record)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Sequence)
            | preserves::ValueClass::Compound(preserves::CompoundClass::Set) => {
                for child in current.iter() {
                    stack.push(crate::codec::value_to_iovalue(&child));
                }
            }
            preserves::ValueClass::Compound(preserves::CompoundClass::Dictionary) => {
                for (key, value) in current.entries() {
                    stack.push(crate::codec::value_to_iovalue(&key));
                    stack.push(crate::codec::value_to_iovalue(&value));
                }
            }
        }
    }
    encrypted_refs.sort();
    encrypted_refs.dedup();
    Ok(encrypted_refs)
}
