pub const WORLD_COMMIT_RECORD: &str = "molten-world-commit-v1";
pub const WORLD_COMMIT_CAPTURE_RECEIPT_RECORD: &str = "molten-world-commit-capture-receipt-v1";
pub const WORLD_COMMIT_CLOSURE_REPORT_RECORD: &str = "molten-world-commit-closure-report-v1";
pub const WORLD_COMMIT_RESTORE_PLAN_RECORD: &str = "molten-world-commit-restore-plan-v1";

const WORLD_COMMIT_NON_CLAIM_COUNT: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum RevisionNonClaim {
    IntegrityIsNotAuthority,
    CoherentCutIsNotCrossStoreAtomicity,
    ClosureIsNotRestorability,
    RestorePlanIsNotAdmission,
    HistoricalAuthorityIsNotCurrent,
    OpaqueStateIsNotSemanticMerge,
    ExternalRealmCompatibilityIsNotClaimed,
}

impl RevisionNonClaim {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::IntegrityIsNotAuthority => "world-commit-integrity-is-not-authority",
            Self::CoherentCutIsNotCrossStoreAtomicity => "fenced-coherent-cut-is-not-cross-store-atomicity",
            Self::ClosureIsNotRestorability => "root-closure-is-not-restorability",
            Self::RestorePlanIsNotAdmission => "restore-plan-is-not-current-runtime-admission",
            Self::HistoricalAuthorityIsNotCurrent => "historical-authority-observation-is-not-current-authority",
            Self::OpaqueStateIsNotSemanticMerge => "opaque-state-is-not-logical-state-or-semantic-merge",
            Self::ExternalRealmCompatibilityIsNotClaimed => "no-external-realmcommit-compatibility-claim",
        }
    }
}

pub const WORLD_COMMIT_NON_CLAIMS: [RevisionNonClaim; WORLD_COMMIT_NON_CLAIM_COUNT] = [
    RevisionNonClaim::IntegrityIsNotAuthority,
    RevisionNonClaim::CoherentCutIsNotCrossStoreAtomicity,
    RevisionNonClaim::ClosureIsNotRestorability,
    RevisionNonClaim::RestorePlanIsNotAdmission,
    RevisionNonClaim::HistoricalAuthorityIsNotCurrent,
    RevisionNonClaim::OpaqueStateIsNotSemanticMerge,
    RevisionNonClaim::ExternalRealmCompatibilityIsNotClaimed,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalRevision {
    pub core: molten_core::world_commit::RevisionBase,
    pub commit_ref: molten_core::world_commit::WorldCommitRef,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

// r[impl molten.world_commit.core]
pub fn canonical_revision(
    core: &molten_core::world_commit::RevisionBase,
    bounds: &molten_core::world_commit::RevisionBounds,
) -> molten_node_host::error::Result<CanonicalRevision> {
    let normalized =
        molten_core::world_commit::validate_and_normalize_base(core, bounds).map_err(core_validation_error)?;
    let value = revision_value(&normalized);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let commit_ref = molten_core::world_commit::identify_revision(&bytes).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("world commit identity denied: {issue:?}"))
    })?;
    Ok(CanonicalRevision {
        core: normalized,
        commit_ref,
        value,
        bytes,
    })
}

pub fn revision_value(core: &molten_core::world_commit::RevisionBase) -> preserves::IOValue {
    molten_preserves_shell::record(WORLD_COMMIT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_commit::WORLD_COMMIT_SCHEMA),
        molten_preserves_shell::record("version", vec![molten_preserves_shell::string(core.version.as_str())]),
        molten_preserves_shell::record("profile", vec![
            molten_preserves_shell::string(core.profile.kind.as_str()),
            molten_preserves_shell::string(core.profile.profile_ref.as_str()),
            molten_preserves_shell::optional_ref_value(
                core.profile.cohort_ref.as_ref().map(|reference| reference.as_str()),
            ),
        ]),
        molten_preserves_shell::record("parents", vec![molten_preserves_shell::sequence(
            core.parents.iter().map(|parent| molten_preserves_shell::string(parent.as_str())).collect(),
        )]),
        molten_preserves_shell::record("roots", vec![molten_preserves_shell::sequence(
            core.roots.iter().map(root_value).collect(),
        )]),
        molten_preserves_shell::record("completeness", vec![molten_preserves_shell::sequence(
            core.completeness
                .required_roots
                .iter()
                .map(|kind| molten_preserves_shell::string(kind.as_str()))
                .collect(),
        )]),
    ])
}

pub(crate) fn root_value(root: &molten_core::world_commit::RevisionRootRef) -> preserves::IOValue {
    molten_preserves_shell::record("typed-root", vec![
        molten_preserves_shell::string(root.kind().as_str()),
        molten_preserves_shell::string(root.as_str()),
    ])
}

fn core_validation_error(issues: Vec<molten_core::world_commit::RecordError>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world commit core validation denied: {issues:?}"))
}
