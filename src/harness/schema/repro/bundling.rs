pub fn repro_bundle_value(report_value: &preserves::IOValue) -> crate::failures::Result<preserves::IOValue> {
    repro_bundle_value_with_command(report_value, &default_report_bundle_command())
}

pub fn repro_bundle_value_with_command(
    report_value: &preserves::IOValue,
    command: &[String],
) -> crate::failures::Result<preserves::IOValue> {
    let report = super::super::trace::reading::parse_report(report_value)?;
    debug_assert!(!report.report_ref.is_empty());
    debug_assert!(!report.suite_ref.is_empty());
    Ok(crate::codec::record("harness-repro-bundle-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REPRO_BUNDLE_SCHEMA),
        crate::codec::record("bundle-kind", vec![crate::codec::string("report")]),
        tool_value(),
        command_value(command),
        replay_instructions_value(&[
            &["molten", "test", "report", "validate", "report.preserves"][..],
            &["molten", "test", "replay", "report.preserves"][..],
            &["molten", "test", "report", "show", "report.preserves"][..],
            &["molten", "test", "gate", "check", "refs.preserves"][..],
        ]),
        super::super::bundles::manifest::report_artifact_refs_value(&report, None, None)?,
        crate::codec::string(&report.report_ref),
        crate::codec::string(&report.suite_ref),
        crate::codec::string(&report.initial_state_hash),
        crate::codec::string(&report.final_state_hash),
        crate::codec::string(&report.replay_status),
        crate::codec::string(&report.profile),
        super::super::vetting::roster::actor_registry_value(&report.actors),
        super::super::trace::tape::effect_log_value(&report.effect_log),
        report.suite_value,
        report_value.clone(),
    ]))
}

pub fn sealed_repro_bundle_value_with_command_and_receipt(
    report_value: &preserves::IOValue,
    command: &[String],
    receipt_value: &preserves::IOValue,
) -> crate::failures::Result<preserves::IOValue> {
    let report = super::super::trace::reading::parse_report(report_value)?;
    let gate_receipt_ref = crate::codec::canonical_hash(receipt_value)?;
    let redaction_policy = super::super::filters::disclosure::redaction_policy_value();
    let redaction_policy_ref = crate::codec::canonical_hash(&redaction_policy)?;
    let redaction_gate = super::super::filters::disclosure::redaction_gate_value(report_value, &report)?;
    let redaction_gate_ref = crate::codec::canonical_hash(&redaction_gate)?;
    let seal = super::super::bundles::sealing::repro_seal_value(&report, &gate_receipt_ref);
    let sealed_checks = super::super::bundles::sealing::sealed_repro_checks_value();
    debug_assert!(!gate_receipt_ref.is_empty());
    debug_assert!(!redaction_gate_ref.is_empty());
    Ok(crate::codec::record("harness-repro-bundle-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REPRO_BUNDLE_SCHEMA),
        crate::codec::record("bundle-kind", vec![crate::codec::string("report")]),
        tool_value(),
        command_value(command),
        replay_instructions_value(&[
            &["molten", "test", "report", "validate", "report.preserves"][..],
            &["molten", "test", "replay", "report.preserves"][..],
            &["molten", "test", "report", "show", "report.preserves"][..],
            &["molten", "test", "gate", "check", "refs.preserves"][..],
        ]),
        super::super::bundles::manifest::report_artifact_refs_value(
            &report,
            Some(&gate_receipt_ref),
            Some((&redaction_policy_ref, &redaction_gate_ref)),
        )?,
        crate::codec::string(&report.report_ref),
        crate::codec::string(&report.suite_ref),
        crate::codec::string(&report.initial_state_hash),
        crate::codec::string(&report.final_state_hash),
        crate::codec::string(&report.replay_status),
        crate::codec::string(&report.profile),
        super::super::vetting::roster::actor_registry_value(&report.actors),
        super::super::trace::tape::effect_log_value(&report.effect_log),
        report.suite_value,
        report_value.clone(),
        redaction_policy,
        redaction_gate,
        seal,
        receipt_value.clone(),
        sealed_checks,
    ]))
}

pub fn profiled_repro_bundle_value_with_command(
    report_value: &preserves::IOValue,
    command: &[String],
    profile: super::super::model::ReproExportProfile,
) -> crate::failures::Result<preserves::IOValue> {
    if profile == super::super::model::ReproExportProfile::DenySensitive {
        return Err(crate::failures::Failure::invalid_harness(
            "deny-sensitive repro export must use sealed pass bundle construction",
        ));
    }
    let source_report = super::super::trace::reading::parse_report(report_value)?;
    let policy_value = super::super::filters::disclosure::redaction_policy_value();
    let policy_ref = crate::codec::canonical_hash(&policy_value)?;
    let transform = super::super::filters::masking::redacted_report_for_profile(
        report_value,
        &source_report,
        profile,
        &policy_ref,
    )?;
    let output_report = super::super::trace::reading::parse_report(&transform.report_value)?;
    let export_profile_value = super::super::filters::audience::repro_export_profile_value(profile);
    let export_profile_ref = crate::codec::canonical_hash(&export_profile_value)?;
    let mut artifact_refs =
        profiled_artifact_refs(&output_report, &source_report, &policy_ref, export_profile_ref, &transform)?;
    let private_profile_value = private_bundle_profile_if_encrypted(profile, &export_profile_value, &transform)?.map(
        |(value, profile_hash)| {
            artifact_refs.push(("private-bundle-profile".to_string(), profile_hash));
            value
        },
    );
    let mut fields = vec![
        crate::codec::string(crate::codec::HARNESS_REPRO_BUNDLE_SCHEMA),
        crate::codec::record("bundle-kind", vec![crate::codec::string("report")]),
        tool_value(),
        command_value(command),
        replay_instructions_value(&[
            &["molten", "test", "report", "show", "report.preserves"][..],
            &["molten", "test", "repro", "unpack", "refs.preserves"][..],
            &["molten", "test", "repro", "verify", "refs.preserves"][..],
        ]),
        artifact_refs_owned_value(&artifact_refs),
        crate::codec::string(&source_report.report_ref),
        crate::codec::string(&source_report.suite_ref),
        crate::codec::string(&output_report.report_ref),
        crate::codec::string(&output_report.suite_ref),
        crate::codec::string(&output_report.initial_state_hash),
        crate::codec::string(&output_report.final_state_hash),
        crate::codec::string(&output_report.replay_status),
        crate::codec::string(&output_report.profile),
        export_profile_value,
        super::super::vetting::roster::actor_registry_value(&output_report.actors),
        super::super::trace::tape::effect_log_value(&output_report.effect_log),
        output_report.suite_value,
        transform.report_value,
        policy_value,
        transform.manifest_value,
        transform.receipt_value,
    ];
    if let Some(private_profile_value) = private_profile_value {
        fields.push(private_profile_value);
    }
    fields.push(super::super::filters::audience::profiled_repro_checks_value(profile));
    debug_assert_ne!(profile, super::super::model::ReproExportProfile::DenySensitive);
    debug_assert!(fields.len() >= 23);
    Ok(crate::codec::record("harness-repro-bundle-v1", fields))
}

fn profiled_artifact_refs(
    output_report: &super::super::model::Report,
    source_report: &super::super::model::Report,
    policy_ref: &str,
    export_profile_ref: String,
    transform: &super::super::filters::masking::ProfiledTransformOutput,
) -> crate::failures::Result<Vec<(String, String)>> {
    let mut artifact_refs = super::super::bundles::manifest::report_artifact_refs(output_report, None, None)?;
    artifact_refs.extend([
        ("source-report".to_string(), source_report.report_ref.clone()),
        ("source-suite".to_string(), source_report.suite_ref.clone()),
        ("redaction-policy".to_string(), policy_ref.to_string()),
        ("export-profile".to_string(), export_profile_ref),
        ("redaction-transform-manifest".to_string(), transform.manifest_ref.clone()),
        ("redaction-transform".to_string(), transform.receipt_ref.clone()),
    ]);
    Ok(artifact_refs)
}

fn private_bundle_profile_if_encrypted(
    profile: super::super::model::ReproExportProfile,
    export_profile_value: &preserves::IOValue,
    transform: &super::super::filters::masking::ProfiledTransformOutput,
) -> crate::failures::Result<Option<(preserves::IOValue, String)>> {
    if profile != super::super::model::ReproExportProfile::EncryptedPrivate {
        return Ok(None);
    }
    let value = crate::vault::private_bundle_profile_value(&crate::vault::PrivateBundleProfileInput {
        profile_ref: crate::codec::canonical_hash(export_profile_value)?,
        encrypted_refs: transform.encrypted_refs.clone(),
        reveal_receipt_refs: Vec::new(),
        transform_receipt_ref: transform.receipt_ref.clone(),
        is_gate_preserving: false,
    })?;
    let profile_hash = crate::codec::canonical_hash(&value)?;
    Ok(Some((value, profile_hash)))
}

pub fn failure_repro_bundle_value(failure_value: &preserves::IOValue) -> crate::failures::Result<preserves::IOValue> {
    failure_repro_bundle_value_with_command(failure_value, &default_failure_bundle_command())
}

pub fn failure_repro_bundle_value_with_command(
    failure_value: &preserves::IOValue,
    command: &[String],
) -> crate::failures::Result<preserves::IOValue> {
    let failure = super::super::trace::outcome::parse_failure(failure_value)?;
    Ok(crate::codec::record("harness-repro-bundle-v1", vec![
        crate::codec::string(crate::codec::HARNESS_REPRO_BUNDLE_SCHEMA),
        crate::codec::record("bundle-kind", vec![crate::codec::string("failure")]),
        tool_value(),
        command_value(command),
        replay_instructions_value(&[
            &["molten", "test", "report", "show", "failure.preserves"][..],
            &["molten", "test", "gate", "check", "failure.preserves"][..],
        ]),
        artifact_refs_value(&[("failure", failure.failure_ref.as_str())]),
        crate::codec::string(failure.failure_ref),
        failure_value.clone(),
    ]))
}

fn tool_value() -> preserves::IOValue {
    crate::codec::record("tool", vec![
        crate::codec::string("molten"),
        crate::codec::string(env!("CARGO_PKG_VERSION")),
    ])
}

fn command_value(command: &[String]) -> preserves::IOValue {
    crate::codec::record("command", vec![crate::codec::sequence(
        command.iter().map(crate::codec::string).collect(),
    )])
}

fn replay_instructions_value(instructions: &[&[&str]]) -> preserves::IOValue {
    crate::codec::record("replay-instructions", vec![crate::codec::sequence(
        instructions
            .iter()
            .map(|instruction| {
                crate::codec::sequence(instruction.iter().map(|part| crate::codec::string(*part)).collect())
            })
            .collect(),
    )])
}

fn artifact_refs_value(refs: &[(&str, &str)]) -> preserves::IOValue {
    crate::codec::record("artifact-refs", vec![crate::codec::sequence(
        refs.iter()
            .map(|(kind, artifact_ref)| {
                crate::codec::record("artifact-ref", vec![
                    crate::codec::string(*kind),
                    crate::codec::string(*artifact_ref),
                ])
            })
            .collect(),
    )])
}

pub(in super::super) fn artifact_refs_owned_value(refs: &[(String, String)]) -> preserves::IOValue {
    crate::codec::record("artifact-refs", vec![crate::codec::sequence(
        refs.iter()
            .map(|(kind, artifact_ref)| {
                crate::codec::record("artifact-ref", vec![
                    crate::codec::string(kind),
                    crate::codec::string(artifact_ref),
                ])
            })
            .collect(),
    )])
}

fn default_report_bundle_command() -> Vec<String> {
    [
        "molten",
        "test",
        "repro",
        "export",
        "report.preserves",
        "--out",
        "repro",
    ]
    .iter()
    .map(|part| (*part).to_string())
    .collect()
}

fn default_failure_bundle_command() -> Vec<String> {
    [
        "molten",
        "test",
        "repro",
        "export",
        "failure.preserves",
        "--out",
        "repro",
    ]
    .iter()
    .map(|part| (*part).to_string())
    .collect()
}
