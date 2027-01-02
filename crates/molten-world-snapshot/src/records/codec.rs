use super::*;

pub(super) fn parse_synchronization(
    value: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<Option<CheckpointSynchronization>> {
    let inner = named_field_value(value, "synchronization")?;
    if inner.collect_simple_record("none", Some(0)).is_some() {
        return Ok(None);
    }
    let some = inner.collect_simple_record("some", Some(1)).ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("snapshot synchronization must be <none> or <some FACT>")
    })?;
    let synchronization_value = molten_preserves_shell::value_to_iovalue(&some[0]);
    let fields =
        molten_preserves_shell::simple_record_fields(&synchronization_value, "synchronization", SYNCHRONIZATION_ARITY)?;
    let logical_commit_ref = molten_core::world_commit::WorldCommitRef::new(
        molten_preserves_shell::required_content_ref_string(&fields[0], "synchronized logical commit")?,
    )
    .map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid synchronized commit: {issue:?}"))
    })?;
    let opaque_ref = molten_preserves_shell::required_content_ref_string(&fields[1], "synchronized opaque root")?;
    let opaque_snapshot_ref = molten_core::world_commit::RevisionRootRef::parse(
        molten_core::world_commit::RootKind::OpaqueMachineSnapshot,
        opaque_ref,
    )
    .map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("invalid synchronized opaque root: {issue:?}"))
    })?;
    let observation_ref =
        molten_preserves_shell::required_content_ref_string(&fields[2], "snapshot synchronization observation")?;
    debug_assert!(!logical_commit_ref.as_str().is_empty());
    debug_assert!(!observation_ref.is_empty());
    Ok(Some(CheckpointSynchronization {
        logical_commit_ref,
        opaque_snapshot_ref,
        observation_ref,
    }))
}

pub(super) fn required_named_string(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::required_string_field(&named_field_value(value, label)?, label)
}

pub(super) fn required_named_ref(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<String> {
    molten_preserves_shell::required_content_ref_string(&named_field_value(value, label)?, label)
}

pub(super) fn required_named_sequence(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
    maximum: usize,
) -> molten_node_host::error::Result<Vec<preserves::Value<preserves::IOValue>>> {
    let inner = named_field_value(value, label)?;
    let values = molten_preserves_shell::required_sequence_field(&inner, label)?;
    if values.len() > maximum {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "snapshot {label} count {} exceeds maximum {maximum}",
            values.len()
        )));
    }
    Ok(values.into_owned())
}

pub(super) fn parse_named_boolean(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<bool> {
    let inner = named_field_value(value, label)?;
    if inner.collect_simple_record("true", Some(0)).is_some() {
        return Ok(true);
    }
    if inner.collect_simple_record("false", Some(0)).is_some() {
        return Ok(false);
    }
    Err(molten_node_host::error::Failure::invalid_harness(format!(
        "snapshot {label} must be <true> or <false>"
    )))
}

pub(super) fn named_field_value(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<preserves::Value<preserves::IOValue>> {
    let owned = molten_preserves_shell::value_to_iovalue(value);
    let fields = molten_preserves_shell::simple_record_fields(&owned, label, 1)?;
    Ok(fields[0].clone())
}

pub(super) fn checkpoint_parse_issue(issue: CheckpointIssue) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("snapshot descriptor parse denied: {issue:?}"))
}

pub(super) fn canonical(
    kind: CheckpointDigestKind,
    value: preserves::IOValue,
) -> molten_node_host::error::Result<CanonicalCheckpointArtifact> {
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let artifact_ref = identify_checkpoint_artifact(kind, &bytes).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("snapshot identity denied: {issue:?}"))
    })?;
    Ok(CanonicalCheckpointArtifact {
        artifact_ref,
        value,
        bytes,
    })
}

pub(super) fn component_value(component: &CheckpointComponent) -> preserves::IOValue {
    record("snapshot-component", vec![
        string(component.kind.as_str()),
        string(&component.identity),
        component
            .root
            .as_ref()
            .map_or_else(|| record("none", Vec::new()), |root| record("some", vec![root_value(root)])),
        string(component.owner.as_str()),
    ])
}

pub(super) fn root_value(root: &molten_core::world_commit::RevisionRootRef) -> preserves::IOValue {
    record("typed-root", vec![string(root.kind().as_str()), string(root.as_str())])
}

pub(super) fn issue_value(issue: &CheckpointIssue) -> preserves::IOValue {
    let (code, detail) = match issue {
        CheckpointIssue::DuplicateComponent(kind) => ("duplicate-component", Some(kind.as_str())),
        CheckpointIssue::MissingComponent(kind) => ("missing-component", Some(kind.as_str())),
        CheckpointIssue::UnexpectedComponent(kind) => ("unexpected-component", Some(kind.as_str())),
        CheckpointIssue::DuplicateCohortFact(kind) => ("duplicate-cohort-fact", Some(kind.as_str())),
        CheckpointIssue::MissingCohortFact(kind) => ("missing-cohort-fact", Some(kind.as_str())),
        CheckpointIssue::UnexpectedCohortFact(kind) => ("unexpected-cohort-fact", Some(kind.as_str())),
        CheckpointIssue::WrongOwner(kind) => ("wrong-owner", Some(kind.as_str())),
        CheckpointIssue::MissingRoot(kind) => ("missing-root", Some(kind.as_str())),
        CheckpointIssue::WrongRootKind(kind) => ("wrong-root-kind", Some(kind.as_str())),
        CheckpointIssue::UnexpectedRoot(kind) => ("unexpected-root", Some(kind.as_str())),
        CheckpointIssue::CohortMismatch(kind) => ("cohort-mismatch", Some(kind.as_str())),
        issue => (simple_issue_code(issue), None),
    };
    debug_assert!(!code.is_empty());
    debug_assert!(detail.is_none_or(|value| !value.is_empty()));
    record("snapshot-issue", vec![
        string(code),
        detail.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value)])),
    ])
}

fn simple_issue_code(issue: &CheckpointIssue) -> &'static str {
    match issue {
        CheckpointIssue::UnsupportedProfile => "unsupported-profile",
        CheckpointIssue::UnsupportedComponentKind => "unsupported-component-kind",
        CheckpointIssue::UnsupportedCohortFact => "unsupported-cohort-fact",
        CheckpointIssue::UnsupportedOwner => "unsupported-owner",
        CheckpointIssue::TooManyComponents => "too-many-components",
        CheckpointIssue::TooManyCohortFacts => "too-many-cohort-facts",
        CheckpointIssue::EmptyIdentity => "empty-identity",
        CheckpointIssue::LiveHandleCaptured => "live-handle-captured",
        CheckpointIssue::UnexpectedSynchronization => "unexpected-synchronization",
        CheckpointIssue::InvalidContentIdentity => "invalid-content-identity",
        CheckpointIssue::InvalidOverlayIdentity => "invalid-overlay-identity",
        CheckpointIssue::ReceiptBoundExceeded => "receipt-bound-exceeded",
        CheckpointIssue::ReceiptNonClaimsIncomplete => "receipt-non-claims-incomplete",
        CheckpointIssue::CohortIdentityMismatch => "cohort-identity-mismatch",
        CheckpointIssue::OpaqueMergeDenied => "opaque-merge-denied",
        CheckpointIssue::CurrentAdmissionDenied => "current-admission-denied",
        CheckpointIssue::EmptyClonePlan => "empty-clone-plan",
        CheckpointIssue::ChildBoundExceeded => "child-bound-exceeded",
        CheckpointIssue::ParentMismatch => "parent-mismatch",
        CheckpointIssue::OverlayCollision => "overlay-collision",
        CheckpointIssue::PartialOverlaySet => "partial-overlay-set",
        CheckpointIssue::DuplicateComponent(_)
        | CheckpointIssue::MissingComponent(_)
        | CheckpointIssue::UnexpectedComponent(_)
        | CheckpointIssue::DuplicateCohortFact(_)
        | CheckpointIssue::MissingCohortFact(_)
        | CheckpointIssue::UnexpectedCohortFact(_)
        | CheckpointIssue::WrongOwner(_)
        | CheckpointIssue::MissingRoot(_)
        | CheckpointIssue::WrongRootKind(_)
        | CheckpointIssue::UnexpectedRoot(_)
        | CheckpointIssue::CohortMismatch(_) => "typed-issue",
    }
}

pub(super) fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

pub(super) fn non_claims() -> preserves::IOValue {
    field("non-claims", sequence(SNAPSHOT_NON_CLAIMS.iter().map(string).collect()))
}

pub(super) fn optional_ref(value: Option<&str>) -> preserves::IOValue {
    molten_preserves_shell::optional_ref_value(value)
}

pub(super) fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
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
