use super::*;

const WORLD_HEAD_CLAIM_FIELD_COUNT: u64 = 10;
const WORLD_COMMIT_ARTIFACT_PROFILE: &str = "molten-world-commit-v1";
const WORLD_HEAD_CLAIM_ARTIFACT_PROFILE: &str = "molten-world-head-claim-v1";
const WORLD_HEAD_POLICY_ARTIFACT_PROFILE: &str = "molten-world-head-policy-v1";

#[derive(Debug, Clone)]
pub struct CanonicalTipClaim {
    pub claim: molten_core::world_head::TipClaim,
    pub claim_ref: molten_core::world_head::WorldHeadClaimRef,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct TipArtifactAuthInput<'a> {
    pub producer_id: &'a str,
    pub key_id: &'a str,
    pub key_identity: artifact_auth_core::ArtifactRef,
}

#[derive(Debug, Clone)]
pub struct CanonicalTipConflict {
    pub conflict_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct TipTransitionReceiptInput<'a> {
    pub decision: &'a str,
    pub plan: Option<&'a molten_core::world_head::TipTransitionPlan>,
    pub claim_ref: &'a molten_core::world_head::WorldHeadClaimRef,
    pub statement_ref: &'a molten_core::world_head::WorldHeadStatementRef,
    pub authentication_decision_ref: &'a str,
    pub authority_ref: &'a str,
    pub issue_codes: &'a [String],
}

#[derive(Debug, Clone)]
pub struct CanonicalTipTransitionReceipt {
    pub receipt_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

pub fn canonical_tip_claim(
    claim: &molten_core::world_head::TipClaim,
) -> molten_node_host::error::Result<CanonicalTipClaim> {
    let value = tip_claim_value(claim);
    molten_preserves_shell::validate_boundary_schema(&value, &WORLD_HEAD_CLAIM_BOUNDARY_SCHEMA)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let claim_ref =
        molten_core::world_head::WorldHeadClaimRef::new(molten_preserves_shell::content_ref_from_bytes(&bytes))
            .map_err(|error| {
                molten_node_host::error::Failure::invalid_harness(format!("world-head claim identity failed: {error}"))
            })?;
    Ok(CanonicalTipClaim {
        claim: claim.clone(),
        claim_ref,
        value,
        bytes,
    })
}

pub fn parse_canonical_tip_claim(bytes: &[u8]) -> molten_node_host::error::Result<CanonicalTipClaim> {
    let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
    let fields = molten_preserves_shell::simple_record_fields(
        &decoded.value,
        WORLD_HEAD_CLAIM_RECORD,
        WORLD_HEAD_CLAIM_FIELD_COUNT,
    )?;
    let schema = molten_preserves_shell::required_string_field(&fields[0], "world-head claim schema")?;
    if schema != molten_core::world_head::WORLD_HEAD_CLAIM_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness("unsupported world-head claim schema"));
    }
    let branch_id = molten_core::world_head::TipBranchId::new(molten_preserves_shell::required_string_field(
        &named_field_value(&fields[1], "branch-id")?,
        "world-head branch id",
    )?)
    .map_err(reference_error)?;
    let branch_class = molten_core::world_head::TipBranchClass::parse(&molten_preserves_shell::required_string_field(
        &named_field_value(&fields[2], "branch-class")?,
        "world-head branch class",
    )?)
    .map_err(reference_error)?;
    let expected_head = molten_preserves_shell::optional_content_ref_string(
        &named_field_value(&fields[3], "expected-head")?,
        "expected world head",
    )?
    .map(molten_core::world_commit::WorldCommitRef::new)
    .transpose()
    .map_err(tip_commit_reference_error)?;
    let successor_head =
        molten_core::world_commit::WorldCommitRef::new(molten_preserves_shell::required_content_ref_string(
            &named_field_value(&fields[4], "successor-head")?,
            "successor world head",
        )?)
        .map_err(tip_commit_reference_error)?;
    let expected_generation =
        required_u64(&named_field_value(&fields[5], "expected-generation")?, "expected world-head generation")?;
    let successor_generation =
        required_u64(&named_field_value(&fields[6], "successor-generation")?, "successor world-head generation")?;
    let purpose = molten_core::world_head::TipPurpose::parse(&molten_preserves_shell::required_string_field(
        &named_field_value(&fields[7], "purpose")?,
        "world-head purpose",
    )?)
    .map_err(reference_error)?;
    let policy_ref =
        molten_core::world_head::WorldHeadPolicyRef::new(molten_preserves_shell::required_content_ref_string(
            &named_field_value(&fields[8], "policy-ref")?,
            "world-head policy ref",
        )?)
        .map_err(reference_error)?;
    let source_heads = parse_source_heads(&named_field_value(&fields[9], "source-heads")?)?;
    let claim = molten_core::world_head::TipClaim {
        branch_id,
        branch_class,
        expected_head,
        successor_head,
        expected_generation,
        successor_generation,
        purpose,
        policy_ref,
        source_heads,
    };
    let canonical = canonical_tip_claim(&claim)?;
    if canonical.bytes != decoded.canonical_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("world-head claim bytes are not canonical"));
    }
    debug_assert_eq!(schema, molten_core::world_head::WORLD_HEAD_CLAIM_SCHEMA);
    debug_assert_eq!(canonical.bytes, decoded.canonical_bytes);
    Ok(canonical)
}

fn parse_source_heads(
    source_heads_field: &preserves::Value<preserves::IOValue>,
) -> molten_node_host::error::Result<Vec<molten_core::world_commit::WorldCommitRef>> {
    let source_values = molten_preserves_shell::required_sequence_field(source_heads_field, "world-head source heads")?;
    source_values
        .iter()
        .map(|value| {
            molten_preserves_shell::required_content_ref_string(value, "world-head source head").and_then(|reference| {
                molten_core::world_commit::WorldCommitRef::new(reference).map_err(tip_commit_reference_error)
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()
}

pub fn tip_authentication_scope(
    claim: &CanonicalTipClaim,
) -> molten_node_host::error::Result<artifact_auth_core::AuthenticationScope> {
    let mut parents = Vec::new();
    if let Some(expected) = &claim.claim.expected_head {
        parents.push(artifact_ref(ArtifactRefInput {
            profile: WORLD_COMMIT_ARTIFACT_PROFILE,
            reference: expected.as_str(),
        })?);
    }
    parents.push(artifact_ref(ArtifactRefInput {
        profile: WORLD_COMMIT_ARTIFACT_PROFILE,
        reference: claim.claim.successor_head.as_str(),
    })?);
    parents.sort();
    parents.dedup();
    debug_assert!(!parents.is_empty());
    debug_assert!(parents.len() <= 2);
    Ok(artifact_auth_core::AuthenticationScope {
        domain: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_DOMAIN.to_string(),
        purpose: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PURPOSE.to_string(),
        profile_id: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PROFILE.to_string(),
        subject: artifact_ref(ArtifactRefInput {
            profile: WORLD_HEAD_CLAIM_ARTIFACT_PROFILE,
            reference: claim.claim_ref.as_str(),
        })?,
        parents,
        verifier_context: artifact_ref(ArtifactRefInput {
            profile: WORLD_HEAD_POLICY_ARTIFACT_PROFILE,
            reference: claim.claim.policy_ref.as_str(),
        })?,
    })
}
