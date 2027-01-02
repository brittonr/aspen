use super::*;

pub(super) fn release_bundle_mismatch_diagnostics(
    bundle: &ReleaseEvidenceBundle,
    observed: &ObservedReleaseBundleOutput,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    for diagnostic in [
        ("output-path-ref", &bundle.output_path_ref, &observed.output_path_ref),
        ("report-ref", &bundle.report_ref, &observed.report_ref),
        ("release-gate-ref", &bundle.release_gate_ref, &observed.release_gate_ref),
        ("replay-verify-ref", &bundle.replay_verify_ref, &observed.replay_verify_ref),
        ("replay-index-ref", &bundle.replay_index_ref, &observed.replay_index_ref),
        ("nix-evidence-ref", &bundle.nix_evidence_ref, &observed.nix_evidence_ref),
        ("nix-verify-ref", &bundle.nix_verify_ref, &observed.nix_verify_ref),
        ("summary-ref", &bundle.summary_ref, &observed.summary_ref),
        ("nextest-marker-ref", &bundle.nextest_marker_ref, &observed.nextest_marker_ref),
        ("nextest-check-path", &bundle.nextest_check_path, &observed.nextest_check_path),
    ]
    .into_iter()
    .filter_map(|(label, expected, actual)| mismatch_diagnostic(label, ValueComparison { expected, actual }))
    {
        diagnostics.push_limited_value(
            diagnostic,
            MAX_OPERATOR_DIAGNOSTICS,
            "release evidence bundle verify diagnostics",
        )?;
    }
    for diagnostic in file_ref_mismatch_diagnostics(&bundle.member_refs, &observed.member_refs)? {
        diagnostics.push_limited_value(
            diagnostic,
            MAX_OPERATOR_DIAGNOSTICS,
            "release evidence bundle verify diagnostics",
        )?;
    }
    debug_assert!(diagnostics.len() <= MAX_OPERATOR_DIAGNOSTICS);
    debug_assert!(!bundle.bundle_ref.is_empty());
    Ok(diagnostics)
}

pub(super) fn release_bundle_signature_diagnostics(
    bundle: &ReleaseEvidenceBundle,
    input: &ReleaseEvidenceBundleVerifyInput<'_>,
) -> Result<Vec<String>> {
    let mut diagnostics = Vec::new();
    if input.signed_member_values.is_empty() && !input.is_signed_members_required {
        return Ok(diagnostics);
    }
    let signable_members = release_bundle_signable_members(bundle)?;
    if input.is_signed_members_required && signable_members.is_empty() {
        push_signature_diagnostic(&mut diagnostics, "release bundle has no required signed-member class".to_string())?;
    }
    let mut signed_subject_refs: Vec<(usize, String)> = Vec::new();
    for (signed_index, signed_value) in input.signed_member_values.iter().enumerate() {
        match verify_release_bundle_signed_member(signed_value, input, None) {
            Ok(subject_ref) => {
                if signable_members.iter().any(|(_, member_ref)| member_ref == &subject_ref) {
                    if signed_subject_refs.iter().any(|entry| entry.1.as_str() == subject_ref.as_str()) {
                        push_signature_diagnostic(
                            &mut diagnostics,
                            format!("duplicate signed member receipt for subject {subject_ref}"),
                        )?;
                    }
                    signed_subject_refs.push_limited_value(
                        (signed_index, subject_ref),
                        MAX_OPERATOR_REFS,
                        "release evidence bundle signed member refs",
                    )?;
                } else {
                    push_signature_diagnostic(
                        &mut diagnostics,
                        format!("signed member subject {subject_ref} is not a signable bundle member"),
                    )?;
                }
            }
            Err(error) => {
                push_signature_diagnostic(&mut diagnostics, format!("signed member verification failed: {error}"))?
            }
        }
    }
    if input.is_signed_members_required {
        for (name, member_ref) in &signable_members {
            if let Some((signed_index, _)) =
                signed_subject_refs.iter().find(|(_, subject_ref)| subject_ref == member_ref)
            {
                if let Err(error) = verify_release_bundle_signed_member(
                    &input.signed_member_values[*signed_index],
                    input,
                    Some(member_ref),
                ) {
                    push_signature_diagnostic(
                        &mut diagnostics,
                        format!("signed member receipt for {name} failed subject binding: {error}"),
                    )?;
                }
            } else {
                push_signature_diagnostic(
                    &mut diagnostics,
                    format!("missing signed member receipt for {name}: {member_ref}"),
                )?;
            }
        }
    }
    debug_assert!(diagnostics.len() <= MAX_OPERATOR_DIAGNOSTICS);
    debug_assert!(signed_subject_refs.len() <= MAX_OPERATOR_REFS);
    Ok(diagnostics)
}

pub(super) fn push_signature_diagnostic(diagnostics: &mut impl PushLimited<String>, diagnostic: String) -> Result<()> {
    diagnostics.push_limited_value(
        diagnostic,
        MAX_OPERATOR_DIAGNOSTICS,
        "release evidence bundle signed member diagnostics",
    )
}

pub(super) fn release_bundle_signable_members(bundle: &ReleaseEvidenceBundle) -> Result<Vec<(String, String)>> {
    let mut signable_members = Vec::new();
    for (name, member_ref) in &bundle.member_refs {
        if name.ends_with(".preserves") {
            signable_members.push_limited_value(
                (name.clone(), member_ref.clone()),
                MAX_OPERATOR_REFS,
                "release bundle signable member refs",
            )?;
        }
    }
    Ok(signable_members)
}

pub(super) fn verify_release_bundle_signed_member(
    signed_value: &IoValue,
    input: &ReleaseEvidenceBundleVerifyInput<'_>,
    expected_subject_ref: Option<&str>,
) -> Result<String> {
    if input.signed_keys.is_empty() && input.signed_key_revocations.is_empty() {
        let signed = verify_signed_receipt_with_policy(signed_value, &VerifySignedReceiptPolicy {
            required_purpose: input.signed_purpose,
            trust_root: input.signed_trust_root,
            key: input.signed_key,
            expected_signer: input.signed_signer,
            expected_subject_ref,
        })?;
        Ok(signed.subject_ref)
    } else {
        let signed = verify_signed_receipt_with_keyring_policy(signed_value, &VerifySignedReceiptKeyringPolicy {
            required_purpose: input.signed_purpose,
            trust_root: input.signed_trust_root,
            expected_signer: input.signed_signer,
            expected_subject_ref,
            required_key_ref: input.signed_key_ref,
            required_key_id: input.signed_key_id,
            keys: input.signed_keys,
            revocations: input.signed_key_revocations,
        })?;
        Ok(signed.receipt.subject_ref)
    }
}

pub fn release_export_file_ref(name: &str, bytes: &[u8]) -> String {
    raw_bytes_ref(HashDomain("molten.operator.release-export.file.v1"), name, bytes)
}

pub fn release_export_member_names() -> &'static [&'static str] {
    &[
        "dogfood-report.preserves",
        "dogfood-report.signed.preserves",
        "release-gate.preserves",
        "release-gate.signed.preserves",
        "replay-verify.preserves",
        "replay-verify.signed.preserves",
        "replay-evidence-index.preserves",
        "replay-evidence-index.signed.preserves",
        "dogfood-summary.txt",
        "after-nextest.txt",
        "nix-dogfood-evidence.preserves",
        "nix-dogfood-evidence.signed.preserves",
        "nix-dogfood-verify.preserves",
        "nix-dogfood-verify.signed.preserves",
        "nix-dogfood-verify.txt",
        "release-evidence-bundle.preserves",
        "release-evidence-bundle-verify.preserves",
        "release-evidence-bundle-verify.txt",
        "release-promotion-gate.preserves",
        "release-promotion-gate.txt",
        "release-promotion-gate.signed.preserves",
        "release-promotion-gate-signed-verify.txt",
        "release-promotion-summary.preserves",
        "release-promotion-summary.txt",
        "signed-keyring-import.txt",
    ]
}

pub(super) fn observe_release_export_members(output_path: &Path) -> Result<Vec<(String, String)>> {
    // r[impl molten.filesystem_materialization.root]
    let policy = release_materialization_policy()?;
    let source = crate::materialization::SourceDirectoryRoot::open_existing(output_path)?;
    let mut members = Vec::new();
    for name in release_export_member_names() {
        push_release_export_member(&source, &policy, name, &mut members)?;
    }
    let keyring_path = policy.parse_path("signed-keyring")?;
    let keyring = source.open_subdir(&keyring_path)?;
    for relative in keyring.list_regular_files_recursive(&policy)? {
        let name = format!("signed-keyring/{}", relative.as_str());
        let bytes = keyring.read_path(&relative, policy.max_member_bytes)?;
        members.push_limited_value(
            (name.clone(), release_export_file_ref(&name, &bytes)),
            MAX_OPERATOR_REFS,
            "release export members",
        )?;
    }
    debug_assert!(members.len() >= release_export_member_names().len());
    debug_assert!(members.len() <= MAX_OPERATOR_REFS);
    Ok(members)
}

fn push_release_export_member(
    source: &crate::materialization::SourceDirectoryRoot,
    policy: &crate::materialization::Policy,
    name: &str,
    members: &mut Vec<(String, String)>,
) -> Result<()> {
    let path = policy.parse_path(name)?;
    let bytes = source.read_path(&path, policy.max_member_bytes)?;
    members.push_limited_value(
        (name.to_string(), release_export_file_ref(name, &bytes)),
        MAX_OPERATOR_REFS,
        "release export members",
    )
}

pub(super) fn read_output_text(output_path: &Path, name: &str) -> Result<String> {
    let policy = release_materialization_policy()?;
    let source = crate::materialization::SourceDirectoryRoot::open_existing(output_path)?;
    let path = policy.parse_path(name)?;
    let bytes = source.read_path(&path, policy.max_member_bytes)?;
    String::from_utf8(bytes)
        .map_err(|error| Failure::invalid_harness(format!("release output {name} is not UTF-8: {error}")))
}

pub(super) fn release_materialization_policy() -> Result<crate::materialization::Policy> {
    crate::materialization::Policy::bounded(
        "operator-release-directory-v1",
        crate::materialization::ReplacementPolicy::NoReplace,
    )
}

#[derive(Clone, Copy)]
pub(super) struct HashDomain<'a>(pub(super) &'a str);

#[derive(Clone, Copy)]
pub(super) struct ValueComparison<'a> {
    pub(super) expected: &'a str,
    pub(super) actual: &'a str,
}

pub(super) fn raw_text_ref(domain: HashDomain<'_>, text: &str) -> String {
    let mut bytes = Vec::with_capacity(domain.0.len().saturating_add(text.len()).saturating_add(1));
    bytes.extend_from_slice(domain.0.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(text.as_bytes());
    crate::codec::content_ref_from_bytes(&bytes)
}

pub(super) fn raw_bytes_ref(domain: HashDomain<'_>, name: &str, payload: &[u8]) -> String {
    let mut bytes =
        Vec::with_capacity(domain.0.len().saturating_add(name.len()).saturating_add(payload.len()).saturating_add(2));
    bytes.extend_from_slice(domain.0.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(name.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(payload);
    crate::codec::content_ref_from_bytes(&bytes)
}

pub(super) fn mismatch_diagnostic(label: &str, comparison: ValueComparison<'_>) -> Option<String> {
    if comparison.expected == comparison.actual {
        None
    } else {
        Some(format!("{label} mismatch: evidence={} observed={}", comparison.expected, comparison.actual))
    }
}
