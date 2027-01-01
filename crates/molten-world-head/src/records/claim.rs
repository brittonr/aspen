use super::*;

pub const WORLD_HEAD_CLAIM_RECORD: &str = "world-head-claim";
pub const WORLD_HEAD_STATE_RECORD: &str = "world-head-state";
pub const WORLD_HEAD_CONFLICT_RECORD: &str = "world-head-conflict";
pub const WORLD_HEAD_TRANSITION_RECEIPT_RECORD: &str = "world-head-transition-receipt";
const WORLD_HEAD_CLAIM_FIELD_COUNT: u64 = 10;
pub(super) const WORLD_HEAD_STATE_FIELD_COUNT: u64 = 6;
const WORLD_COMMIT_ARTIFACT_PROFILE: &str = "molten-world-commit-v1";
const WORLD_HEAD_CLAIM_ARTIFACT_PROFILE: &str = "molten-world-head-claim-v1";
const WORLD_HEAD_POLICY_ARTIFACT_PROFILE: &str = "molten-world-head-policy-v1";
pub(super) const TRANSITION_DECISION_ADMITTED: &str = "admitted";
pub(super) const TRANSITION_DECISION_DENIED: &str = "denied";
pub(super) const TRANSITION_DECISION_CONFLICT: &str = "conflict";
pub(super) const TRANSITION_DECISION_APPLIED: &str = "applied";
pub(super) const TRANSITION_DECISION_ALREADY_APPLIED: &str = "already-applied";
pub(super) const TRANSITION_DECISION_STALE: &str = "stale";
pub(super) const TRANSITION_DECISION_UNCERTAIN: &str = "uncertain";
const NON_CLAIM_COUNT: usize = 8;
const WORLD_HEAD_BOUNDARY_SCHEMA_COUNT: usize = 3;
const SCHEMA_FIELD: molten_preserves_shell::BoundaryFieldSpec = molten_preserves_shell::BoundaryFieldSpec {
    label: "schema-id",
    kind: molten_preserves_shell::BoundaryFieldKind::SchemaId,
};

macro_rules! boundary_field {
    ($label:literal, $kind:ident) => {
        molten_preserves_shell::BoundaryFieldSpec {
            label: $label,
            kind: molten_preserves_shell::BoundaryFieldKind::$kind,
        }
    };
}

const WORLD_HEAD_CLAIM_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("branch-id", StringRecord),
    boundary_field!("branch-class", StringRecord),
    boundary_field!("expected-head", OptionalRefRecord),
    boundary_field!("successor-head", RefRecord),
    boundary_field!("expected-generation", U64Record),
    boundary_field!("successor-generation", U64Record),
    boundary_field!("purpose", StringRecord),
    boundary_field!("policy-ref", RefRecord),
    boundary_field!("source-heads", RefSequenceRecord),
];
const WORLD_HEAD_CONFLICT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("branch-id", StringRecord),
    boundary_field!("expected-head", RefRecord),
    boundary_field!("expected-generation", U64Record),
    boundary_field!("members", AnySequenceRecord),
    boundary_field!("conflict-ref", RefRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];
const WORLD_HEAD_TRANSITION_RECEIPT_FIELDS: &[molten_preserves_shell::BoundaryFieldSpec] = &[
    SCHEMA_FIELD,
    boundary_field!("decision", StringRecord),
    boundary_field!("claim-ref", RefRecord),
    boundary_field!("statement-ref", RefRecord),
    boundary_field!("authentication-decision-ref", RefRecord),
    boundary_field!("authority-ref", RefRecord),
    boundary_field!("before-head", OptionalRefRecord),
    boundary_field!("before-generation", AnyRecord),
    boundary_field!("after-head", OptionalRefRecord),
    boundary_field!("after-generation", AnyRecord),
    boundary_field!("currentness", StringRecord),
    boundary_field!("issues", StringSequenceRecord),
    boundary_field!("non-claims", UniqueStringSequenceRecord),
];

pub const WORLD_HEAD_CLAIM_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-head-claim",
        version: "v1",
        record_label: WORLD_HEAD_CLAIM_RECORD,
        schema_id: molten_core::world_head::WORLD_HEAD_CLAIM_SCHEMA,
        fields: WORLD_HEAD_CLAIM_FIELDS,
    };
pub const WORLD_HEAD_CONFLICT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-head-conflict",
        version: "v1",
        record_label: WORLD_HEAD_CONFLICT_RECORD,
        schema_id: molten_core::world_head::WORLD_HEAD_CONFLICT_SCHEMA,
        fields: WORLD_HEAD_CONFLICT_FIELDS,
    };
pub const WORLD_HEAD_TRANSITION_RECEIPT_BOUNDARY_SCHEMA: molten_preserves_shell::BoundarySchemaSpec =
    molten_preserves_shell::BoundarySchemaSpec {
        family: "molten-world-head-transition-receipt",
        version: "v1",
        record_label: WORLD_HEAD_TRANSITION_RECEIPT_RECORD,
        schema_id: molten_core::world_head::WORLD_HEAD_TRANSITION_SCHEMA,
        fields: WORLD_HEAD_TRANSITION_RECEIPT_FIELDS,
    };
pub const WORLD_HEAD_BOUNDARY_SCHEMAS: [molten_preserves_shell::BoundarySchemaSpec; WORLD_HEAD_BOUNDARY_SCHEMA_COUNT] = [
    WORLD_HEAD_CLAIM_BOUNDARY_SCHEMA,
    WORLD_HEAD_CONFLICT_BOUNDARY_SCHEMA,
    WORLD_HEAD_TRANSITION_RECEIPT_BOUNDARY_SCHEMA,
];

pub const WORLD_HEAD_NON_CLAIMS: [&str; NON_CLAIM_COUNT] = [
    "authentication-does-not-grant-branch-authority",
    "generation-fencing-does-not-prove-whole-store-rollback-detection",
    "local-atomicity-does-not-prove-remote-publication",
    "local-head-state-does-not-prove-distributed-consensus",
    "conflict-retention-does-not-select-application-meaning",
    "world-head-receipts-do-not-prove-commit-correctness",
    "world-head-receipts-do-not-prove-effect-release",
    "world-head-receipts-do-not-prove-release-eligibility",
];

#[derive(Debug, Clone)]
pub struct CanonicalWorldHeadClaim {
    pub claim: molten_core::world_head::WorldHeadClaim,
    pub claim_ref: molten_core::world_head::WorldHeadClaimRef,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WorldHeadArtifactAuthInput<'a> {
    pub producer_id: &'a str,
    pub key_id: &'a str,
    pub key_identity: artifact_auth_core::ArtifactRef,
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldHeadConflict {
    pub conflict_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct WorldHeadTransitionReceiptInput<'a> {
    pub decision: &'a str,
    pub plan: Option<&'a molten_core::world_head::WorldHeadTransitionPlan>,
    pub claim_ref: &'a molten_core::world_head::WorldHeadClaimRef,
    pub statement_ref: &'a molten_core::world_head::WorldHeadStatementRef,
    pub authentication_decision_ref: &'a str,
    pub authority_ref: &'a str,
    pub issue_codes: &'a [String],
}

#[derive(Debug, Clone)]
pub struct CanonicalWorldHeadTransitionReceipt {
    pub receipt_ref: String,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

pub fn canonical_world_head_claim(
    claim: &molten_core::world_head::WorldHeadClaim,
) -> molten_node_host::error::Result<CanonicalWorldHeadClaim> {
    let value = world_head_claim_value(claim);
    molten_preserves_shell::validate_boundary_schema(&value, &WORLD_HEAD_CLAIM_BOUNDARY_SCHEMA)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let claim_ref =
        molten_core::world_head::WorldHeadClaimRef::new(molten_preserves_shell::content_ref_from_bytes(&bytes))
            .map_err(|error| {
                molten_node_host::error::Failure::invalid_harness(format!("world-head claim identity failed: {error}"))
            })?;
    Ok(CanonicalWorldHeadClaim {
        claim: claim.clone(),
        claim_ref,
        value,
        bytes,
    })
}

pub fn parse_canonical_world_head_claim(bytes: &[u8]) -> molten_node_host::error::Result<CanonicalWorldHeadClaim> {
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
    let branch_id = molten_core::world_head::WorldBranchId::new(molten_preserves_shell::required_string_field(
        &named_field_value(&fields[1], "branch-id")?,
        "world-head branch id",
    )?)
    .map_err(reference_error)?;
    let branch_class =
        molten_core::world_head::WorldBranchClass::parse(&molten_preserves_shell::required_string_field(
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
    .map_err(world_commit_reference_error)?;
    let successor_head =
        molten_core::world_commit::WorldCommitRef::new(molten_preserves_shell::required_content_ref_string(
            &named_field_value(&fields[4], "successor-head")?,
            "successor world head",
        )?)
        .map_err(world_commit_reference_error)?;
    let expected_generation =
        required_u64(&named_field_value(&fields[5], "expected-generation")?, "expected world-head generation")?;
    let successor_generation =
        required_u64(&named_field_value(&fields[6], "successor-generation")?, "successor world-head generation")?;
    let purpose = molten_core::world_head::WorldHeadPurpose::parse(&molten_preserves_shell::required_string_field(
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
    let claim = molten_core::world_head::WorldHeadClaim {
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
    let canonical = canonical_world_head_claim(&claim)?;
    if canonical.bytes != decoded.canonical_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("world-head claim bytes are not canonical"));
    }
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
                molten_core::world_commit::WorldCommitRef::new(reference).map_err(world_commit_reference_error)
            })
        })
        .collect::<molten_node_host::error::Result<Vec<_>>>()
}

pub fn world_head_authentication_scope(
    claim: &CanonicalWorldHeadClaim,
) -> molten_node_host::error::Result<artifact_auth_core::AuthenticationScope> {
    let mut parents = Vec::new();
    if let Some(expected) = &claim.claim.expected_head {
        parents.push(artifact_ref(WORLD_COMMIT_ARTIFACT_PROFILE, expected.as_str())?);
    }
    parents.push(artifact_ref(WORLD_COMMIT_ARTIFACT_PROFILE, claim.claim.successor_head.as_str())?);
    parents.sort();
    parents.dedup();
    Ok(artifact_auth_core::AuthenticationScope {
        domain: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_DOMAIN.to_string(),
        purpose: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PURPOSE.to_string(),
        profile_id: molten_core::world_head::WORLD_HEAD_ARTIFACT_AUTH_PROFILE.to_string(),
        subject: artifact_ref(WORLD_HEAD_CLAIM_ARTIFACT_PROFILE, claim.claim_ref.as_str())?,
        parents,
        verifier_context: artifact_ref(WORLD_HEAD_POLICY_ARTIFACT_PROFILE, claim.claim.policy_ref.as_str())?,
    })
}
