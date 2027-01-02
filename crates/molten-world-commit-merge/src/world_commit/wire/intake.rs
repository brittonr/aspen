use super::entry::*;

const MAX_CAPTURE_RECEIPT_ISSUES: usize = 64;
const MAX_CAPTURE_RECEIPT_ISSUE_BYTES: usize = 256;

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
    pub persisted_roots: Vec<molten_core::world_commit::RevisionRootRef>,
    pub revision_fences: Vec<molten_core::world_commit::RevisionFence>,
    pub issues: Vec<String>,
    pub publication: PublicationOutcome,
    pub non_claims: Vec<RevisionNonClaim>,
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
    plan: Option<&molten_core::world_commit::RecordPlan>,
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
    debug_assert_eq!(is_success, has_commit);
    debug_assert_eq!(receipt.non_claims, WORLD_COMMIT_NON_CLAIMS);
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
        super::non_claims_value(),
    ])
}
