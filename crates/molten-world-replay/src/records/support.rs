use molten_core::world_replay::*;

const WORLD_REPLAY_RECORD_CONTEXT: &str = "onixresearch.molten.world-replay.record.v1";

pub(super) struct ReceiptValidationInput<'a> {
    pub trace_ref: &'a str,
    pub capsule_ref: &'a str,
    pub profile_ref: &'a str,
    pub dependencies: &'a [String],
    pub diagnostics: &'a [String],
    pub non_claims: &'a [String],
}

pub(super) fn validate_receipt_common(input: &ReceiptValidationInput<'_>) -> molten_node_host::error::Result<()> {
    validate_ref(input.trace_ref, molten_preserves_shell::FieldLabel("replay trace"))?;
    validate_ref(input.capsule_ref, molten_preserves_shell::FieldLabel("replay capsule"))?;
    validate_ref(input.profile_ref, molten_preserves_shell::FieldLabel("replay profile"))?;
    if input.dependencies.len() > MAX_WORLD_REPLAY_DEPENDENCY_REFS {
        return Err(molten_node_host::error::Failure::invalid_harness("world replay dependency refs exceed the bound"));
    }
    for reference in input.dependencies {
        validate_ref(reference, molten_preserves_shell::FieldLabel("replay dependency"))?;
    }
    validate_diagnostics(input.diagnostics)?;
    require_non_claims(input.non_claims)
}

pub(super) fn validate_diagnostics(diagnostics: &[String]) -> molten_node_host::error::Result<()> {
    if diagnostics.len() > MAX_WORLD_REPLAY_DIAGNOSTICS
        || diagnostics
            .iter()
            .any(|diagnostic| diagnostic.is_empty() || diagnostic.len() > MAX_WORLD_REPLAY_TEXT_BYTES)
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay diagnostics are empty or overbound",
        ));
    }
    Ok(())
}

pub(super) fn require_non_claims(non_claims: &[String]) -> molten_node_host::error::Result<()> {
    if non_claims != playback_non_claims() {
        return Err(molten_node_host::error::Failure::invalid_harness("world replay non-claims are incomplete"));
    }
    Ok(())
}

pub(super) fn core_issues(issues: Vec<PlaybackIssue>) -> molten_node_host::error::Result<()> {
    if issues.is_empty() {
        Ok(())
    } else {
        Err(molten_node_host::error::Failure::invalid_harness(format!("world replay record denied: {issues:?}")))
    }
}

pub(super) fn core_issue(issue: PlaybackIssue) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world replay identity denied: {issue:?}"))
}

pub(super) fn validate_ref(
    reference: &str,
    field_name: molten_preserves_shell::FieldLabel<'_>,
) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::require_content_ref_field(reference, field_name)
}

pub(super) struct CanonicalKind<'a> {
    pub(super) identity_kind: &'a str,
    pub(super) record_kind: &'static str,
}

struct DomainTag<'a> {
    context: &'static str,
    kind: &'a str,
}

pub(super) fn canonical(
    kind: CanonicalKind<'_>,
    value: preserves::IOValue,
) -> molten_node_host::error::Result<super::CanonicalPlaybackEntry> {
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    if bytes.len() > MAX_WORLD_REPLAY_CANONICAL_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world replay canonical record exceeds the byte bound",
        ));
    }
    let record_ref = domain_identity_with_context(
        DomainTag {
            context: WORLD_REPLAY_RECORD_CONTEXT,
            kind: kind.identity_kind,
        },
        &bytes,
    )?;
    debug_assert!(bytes.len() <= MAX_WORLD_REPLAY_CANONICAL_BYTES);
    debug_assert!(record_ref.starts_with("blake3:"));
    Ok(super::CanonicalPlaybackEntry {
        kind: kind.record_kind,
        record_ref,
        value,
        bytes,
    })
}

pub(super) fn domain_identity(
    context: &'static str,
    value: &preserves::IOValue,
) -> molten_node_host::error::Result<String> {
    let bytes = molten_preserves_shell::canonical_bytes(value)?;
    domain_identity_with_context(
        DomainTag {
            context,
            kind: "identity",
        },
        &bytes,
    )
}

fn domain_identity_with_context(tag: DomainTag<'_>, bytes: &[u8]) -> molten_node_host::error::Result<String> {
    let mut hasher = blake3::Hasher::new_derive_key(tag.context);
    update(&mut hasher, tag.kind)?;
    let length_bytes = u64::try_from(bytes.len())
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("world replay canonical length exceeds u64"))?;
    hasher.update(&length_bytes.to_be_bytes());
    hasher.update(bytes);
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}

fn update(hasher: &mut blake3::Hasher, value: &str) -> molten_node_host::error::Result<()> {
    let length_bytes = u64::try_from(value.len()).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("world replay identity field length exceeds u64")
    })?;
    hasher.update(&length_bytes.to_be_bytes());
    hasher.update(value.as_bytes());
    Ok(())
}

pub(super) fn non_claims_value(non_claims: &[String]) -> preserves::IOValue {
    field("non-claims", sequence(non_claims.iter().map(string).collect()))
}

pub(super) fn optional_ref(reference: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_ref_value(reference)
}

pub(super) fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

pub(super) fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

pub(super) fn usize_value(value: usize) -> preserves::IOValue {
    u64::try_from(value).map_or_else(|_| number(u64::MAX), number)
}

pub(super) fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

pub(super) fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

pub(super) fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

pub(super) fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}
