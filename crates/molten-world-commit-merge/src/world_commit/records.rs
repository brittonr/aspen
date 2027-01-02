const VALENCE_MOLTEN_ENVELOPE_SCHEMA: &str = "molten.preserves-envelope.v1";
const VALENCE_ARTIFACT_ROLE: &str = "artifact_identity";
const VALENCE_ARTIFACT_KIND: &str = "molten-world-commit";
const VALENCE_VERIFICATION_ROLE: &str = "boundary";
const WORLD_COMMIT_AUTH_DOMAIN: &str = "molten.world-commit";
const WORLD_COMMIT_AUTH_PURPOSE: &str = "world-commit-attestation";
const WORLD_COMMIT_VERIFIER_CONTEXT_PROFILE: &str = "molten-world-commit-verifier-context-v1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalClosureReport {
    pub commit_ref: molten_core::world_commit::WorldCommitRef,
    pub report: molten_core::world_commit::ClosureReport,
    pub report_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalRestorePlan {
    pub plan: molten_core::world_commit::RestorePlan,
    pub plan_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevisionValenceProjection {
    pub row: valence::preserves_evidence::PreservesBridgeRow,
    pub report: valence::preserves_evidence::PreservesEvidenceReport,
}

#[derive(Debug, Clone, Copy)]
pub struct RevisionArtifactAuthInput<'a> {
    pub producer_id: &'a str,
    pub key_id: &'a str,
    pub key_identity_ref: &'a str,
    pub verifier_context_ref: &'a str,
}

// r[impl molten.world_commit.restore]
pub fn canonical_closure_report(
    commit_ref: &molten_core::world_commit::WorldCommitRef,
    report: &molten_core::world_commit::ClosureReport,
) -> molten_node_host::error::Result<CanonicalClosureReport> {
    if report.commit_ref != *commit_ref {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit closure report is bound to a different commit",
        ));
    }
    let value = molten_preserves_shell::record(super::WORLD_COMMIT_CLOSURE_REPORT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_commit::WORLD_COMMIT_CLOSURE_REPORT_SCHEMA),
        molten_preserves_shell::record("commit-ref", vec![molten_preserves_shell::string(commit_ref.as_str())]),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(if report.complete {
            "complete"
        } else {
            "incomplete"
        })]),
        molten_preserves_shell::record("first-missing-root", vec![optional_string_value(
            report.first_missing_root.map(|kind| kind.as_str()),
        )]),
        // r[impl molten.runtime_spine.canonical_preserves_identity_and_embedded_scan]
        molten_preserves_shell::record("issues", vec![strings(
            report.issues.iter().map(molten_core::world_commit::ClosureError::code),
        )]),
        super::non_claims_value(),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let report_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
    debug_assert_eq!(report.commit_ref, *commit_ref);
    debug_assert!(!report_ref.is_empty());
    Ok(CanonicalClosureReport {
        commit_ref: commit_ref.clone(),
        report: report.clone(),
        report_ref,
        value,
        bytes,
    })
}

// r[impl molten.world_commit.restore]
pub fn canonical_restore_plan(
    plan: &molten_core::world_commit::RestorePlan,
) -> molten_node_host::error::Result<CanonicalRestorePlan> {
    let value = molten_preserves_shell::record(super::WORLD_COMMIT_RESTORE_PLAN_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_commit::WORLD_COMMIT_RESTORE_PLAN_SCHEMA),
        molten_preserves_shell::record("commit-ref", vec![molten_preserves_shell::string(plan.commit_ref.as_str())]),
        molten_preserves_shell::record("steps", vec![molten_preserves_shell::sequence(
            plan.steps
                .iter()
                .map(|step| {
                    molten_preserves_shell::record("restore-step", vec![
                        molten_preserves_shell::string(step.kind.as_str()),
                        molten_preserves_shell::optional_ref_value(
                            step.root.as_ref().map(molten_core::world_commit::RevisionRootRef::as_str),
                        ),
                    ])
                })
                .collect(),
        )]),
        molten_preserves_shell::record("replay", vec![molten_preserves_shell::sequence(
            plan.replay
                .iter()
                .map(|item| {
                    molten_preserves_shell::record("root-replay", vec![
                        molten_preserves_shell::string(item.root_kind.as_str()),
                        molten_preserves_shell::string(item.class.as_str()),
                    ])
                })
                .collect(),
        )]),
        molten_preserves_shell::record("current-admission-required", vec![molten_preserves_shell::bool_value(
            molten_preserves_shell::BooleanAtom::from(plan.current_admission_required),
        )]),
        super::non_claims_value(),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let plan_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
    debug_assert!(!bytes.is_empty());
    debug_assert!(!plan_ref.is_empty());
    Ok(CanonicalRestorePlan {
        plan: plan.clone(),
        plan_ref,
        value,
        bytes,
    })
}

// r[impl molten.world_commit.detached_evidence]
pub fn project_revision_to_valence(
    commit: &super::CanonicalRevision,
) -> molten_node_host::error::Result<RevisionValenceProjection> {
    let row = valence::preserves_evidence::PreservesBridgeRow {
        schema_label: VALENCE_MOLTEN_ENVELOPE_SCHEMA.to_string(),
        canonical_bytes: commit.bytes.clone(),
        preserves_content_hash: blake3::hash(&commit.bytes).to_hex().to_string(),
        artifact_role: VALENCE_ARTIFACT_ROLE.to_string(),
        valence_artifact_kind: VALENCE_ARTIFACT_KIND.to_string(),
        verification_role: VALENCE_VERIFICATION_ROLE.to_string(),
        non_claims: vec![valence::preserves_evidence::PRESERVES_BRIDGE_REQUIRED_NON_CLAIM.to_string()],
    };
    let report = valence::preserves_evidence::validate_preserves_bridge(&row);
    if !report.valid {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "world commit Valence projection denied: {:?}",
            report.issues
        )));
    }
    Ok(RevisionValenceProjection { row, report })
}

// r[impl molten.world_commit.detached_evidence]
pub fn project_revision_artifact_auth_statement(
    commit: &super::CanonicalRevision,
    input: RevisionArtifactAuthInput<'_>,
) -> molten_node_host::error::Result<artifact_auth_core::ArtifactStatement> {
    if input.producer_id.is_empty() || input.key_id.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit artifact-auth producer and key ids must not be empty",
        ));
    }
    let parents = commit
        .core
        .parents
        .iter()
        .map(|parent| {
            artifact_ref(ArtifactRefInput {
                profile: molten_core::world_commit::WORLD_COMMIT_ARTIFACT_AUTH_PROFILE,
                reference: parent.as_str(),
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()?;
    debug_assert!(!input.producer_id.is_empty() && !input.key_id.is_empty());
    debug_assert_eq!(parents.len(), commit.core.parents.len());
    Ok(artifact_auth_core::ArtifactStatement {
        schema: artifact_auth_core::STATEMENT_SCHEMA_V1.to_string(),
        scope: artifact_auth_core::AuthenticationScope {
            domain: WORLD_COMMIT_AUTH_DOMAIN.to_string(),
            purpose: WORLD_COMMIT_AUTH_PURPOSE.to_string(),
            profile_id: molten_core::world_commit::WORLD_COMMIT_ARTIFACT_AUTH_PROFILE.to_string(),
            subject: artifact_ref(ArtifactRefInput {
                profile: molten_core::world_commit::WORLD_COMMIT_ARTIFACT_AUTH_PROFILE,
                reference: commit.commit_ref.as_str(),
            })?,
            parents,
            verifier_context: artifact_ref(ArtifactRefInput {
                profile: WORLD_COMMIT_VERIFIER_CONTEXT_PROFILE,
                reference: input.verifier_context_ref,
            })?,
        },
        producer_id: input.producer_id.to_string(),
        key_id: input.key_id.to_string(),
        key_identity: artifact_ref(ArtifactRefInput {
            profile: artifact_auth_core::ED25519_PUBLIC_KEY_PROFILE_V1,
            reference: input.key_identity_ref,
        })?,
    })
}

struct ArtifactRefInput<'a> {
    profile: &'a str,
    reference: &'a str,
}

fn artifact_ref(input: ArtifactRefInput<'_>) -> molten_node_host::error::Result<artifact_auth_core::ArtifactRef> {
    Ok(artifact_auth_core::ArtifactRef {
        profile: input.profile.to_string(),
        algorithm: artifact_auth_core::ALGORITHM_BLAKE3.to_string(),
        digest_hex: molten_preserves_shell::content_ref_hex(input.reference)?.to_string(),
    })
}

pub(crate) fn preflight_shell(input: &super::CaptureInput) -> Vec<String> {
    let mut issues = molten_core::world_commit::validate_bounds(&input.bounds)
        .iter()
        .map(molten_core::world_commit::RecordError::code)
        .collect::<Vec<_>>();
    if !issues.is_empty() {
        return issues;
    }
    if input.parents.len() > input.bounds.max_parents {
        return vec!["parent-count-exceeds-bound".to_string()];
    }
    if input.root_kinds.len() > input.bounds.max_roots {
        return vec!["root-kind-count-exceeds-bound".to_string()];
    }
    let unique_parents = input.parents.iter().collect::<std::collections::BTreeSet<_>>();
    if unique_parents.len() != input.parents.len() {
        issues.push("duplicate-parent".to_string());
    }
    let mut unique_kinds = std::collections::BTreeSet::new();
    for kind in &input.root_kinds {
        if !unique_kinds.insert(*kind) {
            issues.push(format!("duplicate-root-kind:{}", kind.as_str()));
        }
    }
    for required in input.profile.kind.required_roots() {
        if !unique_kinds.contains(required) {
            issues.push(format!("missing-required-root-kind:{}", required.as_str()));
        }
    }
    for supplied in &unique_kinds {
        if !input.profile.kind.required_roots().contains(supplied)
            && *supplied != molten_core::world_commit::RootKind::AuthorityObservation
        {
            issues.push(format!("unexpected-root-kind:{}", supplied.as_str()));
        }
    }
    match (input.profile.kind, input.profile.cohort_ref.is_some()) {
        (molten_core::world_commit::SnapshotProfileKind::Logical, true) => {
            issues.push("logical-profile-has-cohort".to_string());
        }
        (
            molten_core::world_commit::SnapshotProfileKind::Opaque
            | molten_core::world_commit::SnapshotProfileKind::Mixed,
            false,
        ) => issues.push("opaque-profile-missing-cohort".to_string()),
        _ => {}
    }
    issues.sort();
    issues.dedup();
    debug_assert!(input.parents.len() <= input.bounds.max_parents);
    debug_assert!(input.root_kinds.len() <= input.bounds.max_roots);
    issues
}

fn optional_string_value(value: Option<&str>) -> preserves::IOValue {
    value.map_or_else(
        || molten_preserves_shell::record("none", Vec::new()),
        |value| molten_preserves_shell::record("some", vec![molten_preserves_shell::string(value)]),
    )
}

fn strings(values: impl IntoIterator<Item = String>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.into_iter().map(molten_preserves_shell::string).collect())
}
