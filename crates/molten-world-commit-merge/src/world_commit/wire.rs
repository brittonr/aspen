pub const WORLD_COMMIT_RECORD: &str = "molten-world-commit-v1";
pub const WORLD_COMMIT_CAPTURE_RECEIPT_RECORD: &str = "molten-world-commit-capture-receipt-v1";
pub const WORLD_COMMIT_CLOSURE_REPORT_RECORD: &str = "molten-world-commit-closure-report-v1";
pub const WORLD_COMMIT_RESTORE_PLAN_RECORD: &str = "molten-world-commit-restore-plan-v1";

const WORLD_COMMIT_NON_CLAIM_COUNT: usize = 7;
const MAX_CAPTURE_RECEIPT_ISSUES: usize = 64;
const MAX_CAPTURE_RECEIPT_ISSUE_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum WorldCommitNonClaim {
    IntegrityIsNotAuthority,
    CoherentCutIsNotCrossStoreAtomicity,
    ClosureIsNotRestorability,
    RestorePlanIsNotAdmission,
    HistoricalAuthorityIsNotCurrent,
    OpaqueStateIsNotSemanticMerge,
    ExternalRealmCompatibilityIsNotClaimed,
}

impl WorldCommitNonClaim {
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

pub const WORLD_COMMIT_NON_CLAIMS: [WorldCommitNonClaim; WORLD_COMMIT_NON_CLAIM_COUNT] = [
    WorldCommitNonClaim::IntegrityIsNotAuthority,
    WorldCommitNonClaim::CoherentCutIsNotCrossStoreAtomicity,
    WorldCommitNonClaim::ClosureIsNotRestorability,
    WorldCommitNonClaim::RestorePlanIsNotAdmission,
    WorldCommitNonClaim::HistoricalAuthorityIsNotCurrent,
    WorldCommitNonClaim::OpaqueStateIsNotSemanticMerge,
    WorldCommitNonClaim::ExternalRealmCompatibilityIsNotClaimed,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalWorldCommit {
    pub core: molten_core::world_commit::WorldCommitCore,
    pub commit_ref: molten_core::world_commit::WorldCommitRef,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

// r[impl molten.world_commit.core]
pub fn canonical_world_commit(
    core: &molten_core::world_commit::WorldCommitCore,
    bounds: &molten_core::world_commit::WorldCommitBounds,
) -> molten_node_host::error::Result<CanonicalWorldCommit> {
    let normalized =
        molten_core::world_commit::validate_and_normalize_core(core, bounds).map_err(core_validation_error)?;
    let value = world_commit_value(&normalized);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let commit_ref = molten_core::world_commit::identify_world_commit(&bytes).map_err(|issue| {
        molten_node_host::error::Failure::invalid_harness(format!("world commit identity denied: {issue:?}"))
    })?;
    Ok(CanonicalWorldCommit {
        core: normalized,
        commit_ref,
        value,
        bytes,
    })
}

pub fn world_commit_value(core: &molten_core::world_commit::WorldCommitCore) -> preserves::IOValue {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum CaptureDecision {
    Published,
    Denied,
}

impl CaptureDecision {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::Denied => "denied",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PublicationOutcome {
    Published,
    AlreadyPresent,
    NotAttempted,
    Uncertain,
}

impl PublicationOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::AlreadyPresent => "already-present",
            Self::NotAttempted => "not-attempted",
            Self::Uncertain => "uncertain",
        }
    }

    pub const fn is_success(self) -> bool {
        matches!(self, Self::Published | Self::AlreadyPresent)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureReceipt {
    pub decision: CaptureDecision,
    pub commit_ref: Option<molten_core::world_commit::WorldCommitRef>,
    pub profile_ref: String,
    pub persisted_roots: Vec<molten_core::world_commit::WorldRootRef>,
    pub revision_fences: Vec<molten_core::world_commit::RevisionFence>,
    pub issues: Vec<String>,
    pub publication: PublicationOutcome,
    pub non_claims: Vec<WorldCommitNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanonicalCaptureReceipt {
    pub receipt: CaptureReceipt,
    pub receipt_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

// r[impl molten.world_commit.capture]
pub fn canonical_capture_receipt(receipt: &CaptureReceipt) -> molten_node_host::error::Result<CanonicalCaptureReceipt> {
    validate_capture_receipt(receipt)?;
    let value = capture_receipt_value(receipt);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let receipt_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
    Ok(CanonicalCaptureReceipt {
        receipt: receipt.clone(),
        receipt_ref,
        value,
        bytes,
    })
}

pub fn denied_capture_receipt(
    profile_ref: &str,
    plan: Option<&molten_core::world_commit::CapturePlan>,
    publication: PublicationOutcome,
    issues: impl IntoIterator<Item = String>,
) -> molten_node_host::error::Result<CanonicalCaptureReceipt> {
    canonical_capture_receipt(&CaptureReceipt {
        decision: CaptureDecision::Denied,
        commit_ref: None,
        profile_ref: profile_ref.to_string(),
        persisted_roots: Vec::new(),
        revision_fences: plan.map_or_else(Vec::new, |plan| plan.revision_fences.clone()),
        issues: issues.into_iter().collect(),
        publication,
        non_claims: WORLD_COMMIT_NON_CLAIMS.to_vec(),
    })
}

fn validate_capture_receipt(receipt: &CaptureReceipt) -> molten_node_host::error::Result<()> {
    molten_preserves_shell::validate_content_ref(&receipt.profile_ref)?;
    if receipt.persisted_roots.len() > molten_core::world_commit::MAX_WORLD_COMMIT_ROOTS {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt root count exceeds bound",
        ));
    }
    if receipt.revision_fences.len() > molten_core::world_commit::MAX_WORLD_COMMIT_REVISION_FENCES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt revision-fence count exceeds bound",
        ));
    }
    if receipt.issues.len() > MAX_CAPTURE_RECEIPT_ISSUES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt issue count exceeds bound",
        ));
    }
    if receipt
        .issues
        .iter()
        .any(|issue| issue.len() > MAX_CAPTURE_RECEIPT_ISSUE_BYTES || issue.chars().any(char::is_control))
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt issue is oversized or contains control text",
        ));
    }
    let has_commit = receipt.commit_ref.is_some();
    let is_success = receipt.decision == CaptureDecision::Published && receipt.publication.is_success();
    if is_success != has_commit {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt success and commit identity disagree",
        ));
    }
    if receipt.decision == CaptureDecision::Published && !receipt.issues.is_empty() {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt cannot publish with denial issues",
        ));
    }
    if receipt.non_claims != WORLD_COMMIT_NON_CLAIMS {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "world commit capture receipt non-claims are incomplete",
        ));
    }
    Ok(())
}

fn capture_receipt_value(receipt: &CaptureReceipt) -> preserves::IOValue {
    molten_preserves_shell::record(WORLD_COMMIT_CAPTURE_RECEIPT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_commit::WORLD_COMMIT_CAPTURE_RECEIPT_SCHEMA),
        molten_preserves_shell::record("decision", vec![molten_preserves_shell::string(receipt.decision.as_str())]),
        molten_preserves_shell::record("commit-ref", vec![molten_preserves_shell::optional_ref_value(
            receipt.commit_ref.as_ref().map(molten_core::world_commit::WorldCommitRef::as_str),
        )]),
        molten_preserves_shell::record("profile-ref", vec![molten_preserves_shell::string(&receipt.profile_ref)]),
        molten_preserves_shell::record("persisted-roots", vec![molten_preserves_shell::sequence(
            receipt.persisted_roots.iter().map(root_value).collect(),
        )]),
        molten_preserves_shell::record("revision-fences", vec![molten_preserves_shell::sequence(
            receipt
                .revision_fences
                .iter()
                .map(|fence| {
                    molten_preserves_shell::record("revision-fence", vec![
                        molten_preserves_shell::string(fence.root_kind.as_str()),
                        molten_preserves_shell::string(&fence.source_id),
                        molten_preserves_shell::u64_value(fence.observed_revision),
                    ])
                })
                .collect(),
        )]),
        molten_preserves_shell::record("publication", vec![molten_preserves_shell::string(
            receipt.publication.as_str(),
        )]),
        molten_preserves_shell::record("issues", vec![molten_preserves_shell::sequence(
            receipt.issues.iter().map(molten_preserves_shell::string).collect(),
        )]),
        non_claims_value(),
    ])
}

pub(crate) fn root_value(root: &molten_core::world_commit::WorldRootRef) -> preserves::IOValue {
    molten_preserves_shell::record("typed-root", vec![
        molten_preserves_shell::string(root.kind().as_str()),
        molten_preserves_shell::string(root.as_str()),
    ])
}

pub(crate) fn non_claims_value() -> preserves::IOValue {
    molten_preserves_shell::record("non-claims", vec![molten_preserves_shell::sequence(
        WORLD_COMMIT_NON_CLAIMS
            .iter()
            .map(|non_claim| molten_preserves_shell::string(non_claim.as_str()))
            .collect(),
    )])
}

fn core_validation_error(issues: Vec<molten_core::world_commit::CaptureIssue>) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world commit core validation denied: {issues:?}"))
}
