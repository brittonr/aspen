use super::*;

pub fn world_head_artifact_statement(
    claim: &CanonicalWorldHeadClaim,
    input: WorldHeadArtifactAuthInput<'_>,
) -> molten_node_host::error::Result<(
    artifact_auth_core::ArtifactStatement,
    molten_core::world_head::WorldHeadStatementRef,
)> {
    let statement = artifact_auth_core::ArtifactStatement {
        schema: artifact_auth_core::STATEMENT_SCHEMA_V1.to_string(),
        scope: world_head_authentication_scope(claim)?,
        producer_id: input.producer_id.to_string(),
        key_id: input.key_id.to_string(),
        key_identity: input.key_identity,
    };
    let statement_identity = artifact_auth_core::statement_identity(&statement).map_err(|_| {
        molten_node_host::error::Failure::invalid_harness("world-head Artifact Auth statement is invalid")
    })?;
    let statement_ref = molten_core::world_head::WorldHeadStatementRef::new(format!("blake3:{statement_identity}"))
        .map_err(reference_error)?;
    Ok((statement, statement_ref))
}

pub fn canonical_world_head_state(
    state: &molten_core::world_head::WorldHeadState,
) -> molten_node_host::error::Result<(String, Vec<u8>)> {
    let value = world_head_state_value(state);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    let state_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
    Ok((state_ref, bytes))
}

pub fn parse_canonical_world_head_state(
    bytes: &[u8],
) -> molten_node_host::error::Result<molten_core::world_head::WorldHeadState> {
    let decoded = molten_preserves_shell::strict_canonical_decode(bytes)?;
    let fields = molten_preserves_shell::simple_record_fields(
        &decoded.value,
        WORLD_HEAD_STATE_RECORD,
        WORLD_HEAD_STATE_FIELD_COUNT,
    )?;
    let schema = molten_preserves_shell::required_string_field(&fields[0], "world-head state schema")?;
    if schema != molten_core::world_head::WORLD_HEAD_TRANSITION_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness("unsupported world-head state schema"));
    }
    let state = molten_core::world_head::WorldHeadState {
        branch_id: molten_core::world_head::WorldBranchId::new(molten_preserves_shell::required_string_field(
            &named_field_value(&fields[1], "branch-id")?,
            "world-head state branch",
        )?)
        .map_err(reference_error)?,
        branch_class: molten_core::world_head::WorldBranchClass::parse(&molten_preserves_shell::required_string_field(
            &named_field_value(&fields[2], "branch-class")?,
            "world-head state class",
        )?)
        .map_err(reference_error)?,
        head: molten_core::world_commit::WorldCommitRef::new(molten_preserves_shell::required_content_ref_string(
            &named_field_value(&fields[3], "head")?,
            "world-head state head",
        )?)
        .map_err(world_commit_reference_error)?,
        generation: required_u64(&named_field_value(&fields[4], "generation")?, "world-head state generation")?,
        policy_ref: molten_core::world_head::WorldHeadPolicyRef::new(
            molten_preserves_shell::required_content_ref_string(
                &named_field_value(&fields[5], "policy-ref")?,
                "world-head state policy",
            )?,
        )
        .map_err(reference_error)?,
    };
    let (_, canonical) = canonical_world_head_state(&state)?;
    if canonical != decoded.canonical_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("world-head state bytes are not canonical"));
    }
    Ok(state)
}

pub fn canonical_world_head_conflict(
    conflict: &molten_core::world_head::WorldHeadConflictSet,
) -> molten_node_host::error::Result<CanonicalWorldHeadConflict> {
    let members = conflict
        .members
        .iter()
        .map(|member| {
            molten_preserves_shell::record("conflict-member", vec![
                molten_preserves_shell::string(member.claim_ref.as_str()),
                molten_preserves_shell::string(member.successor_head.as_str()),
            ])
        })
        .collect::<Vec<_>>();
    let value = molten_preserves_shell::record(WORLD_HEAD_CONFLICT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_head::WORLD_HEAD_CONFLICT_SCHEMA),
        named_field("branch-id", molten_preserves_shell::string(conflict.branch_id.as_str())),
        named_field("expected-head", molten_preserves_shell::string(conflict.expected_head.as_str())),
        named_field("expected-generation", molten_preserves_shell::u64_value(conflict.expected_generation)),
        named_field("members", molten_preserves_shell::sequence(members)),
        named_field("conflict-ref", molten_preserves_shell::string(&conflict.conflict_ref)),
        non_claims_value(),
    ]);
    molten_preserves_shell::validate_boundary_schema(&value, &WORLD_HEAD_CONFLICT_BOUNDARY_SCHEMA)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(CanonicalWorldHeadConflict {
        conflict_ref: molten_preserves_shell::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub fn canonical_world_head_transition_receipt(
    input: &WorldHeadTransitionReceiptInput<'_>,
) -> molten_node_host::error::Result<CanonicalWorldHeadTransitionReceipt> {
    if !matches!(
        input.decision,
        TRANSITION_DECISION_ADMITTED
            | TRANSITION_DECISION_DENIED
            | TRANSITION_DECISION_CONFLICT
            | TRANSITION_DECISION_APPLIED
            | TRANSITION_DECISION_ALREADY_APPLIED
            | TRANSITION_DECISION_STALE
            | TRANSITION_DECISION_UNCERTAIN
    ) {
        return Err(molten_node_host::error::Failure::invalid_harness("unknown world-head receipt decision"));
    }
    let (before_head, before_generation, after_head, after_generation, currentness) = input.plan.map_or(
        (
            None,
            None,
            None,
            None,
            molten_core::world_head::WorldHeadCurrentnessClass::WholeStoreRollbackUnproven,
        ),
        |plan| {
            (
                plan.before.as_ref().map(|state| state.head.as_str()),
                plan.before.as_ref().map(|state| state.generation),
                Some(plan.after.head.as_str()),
                Some(plan.after.generation),
                plan.currentness,
            )
        },
    );
    let value = molten_preserves_shell::record(WORLD_HEAD_TRANSITION_RECEIPT_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_head::WORLD_HEAD_TRANSITION_SCHEMA),
        named_field("decision", molten_preserves_shell::string(input.decision)),
        named_field("claim-ref", molten_preserves_shell::string(input.claim_ref.as_str())),
        named_field("statement-ref", molten_preserves_shell::string(input.statement_ref.as_str())),
        named_field("authentication-decision-ref", molten_preserves_shell::string(input.authentication_decision_ref)),
        named_field("authority-ref", molten_preserves_shell::string(input.authority_ref)),
        named_field("before-head", molten_preserves_shell::optional_ref_value(before_head)),
        named_field("before-generation", optional_u64_value(before_generation)),
        named_field("after-head", molten_preserves_shell::optional_ref_value(after_head)),
        named_field("after-generation", optional_u64_value(after_generation)),
        named_field("currentness", molten_preserves_shell::string(currentness.as_str())),
        named_field(
            "issues",
            molten_preserves_shell::sequence(input.issue_codes.iter().map(molten_preserves_shell::string).collect()),
        ),
        non_claims_value(),
    ]);
    molten_preserves_shell::validate_boundary_schema(&value, &WORLD_HEAD_TRANSITION_RECEIPT_BOUNDARY_SCHEMA)?;
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    Ok(CanonicalWorldHeadTransitionReceipt {
        receipt_ref: molten_preserves_shell::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub(super) fn world_head_claim_value(claim: &molten_core::world_head::WorldHeadClaim) -> preserves::IOValue {
    let mut source_heads =
        claim.source_heads.iter().map(molten_core::world_commit::WorldCommitRef::as_str).collect::<Vec<_>>();
    source_heads.sort_unstable();
    molten_preserves_shell::record(WORLD_HEAD_CLAIM_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_head::WORLD_HEAD_CLAIM_SCHEMA),
        named_field("branch-id", molten_preserves_shell::string(claim.branch_id.as_str())),
        named_field("branch-class", molten_preserves_shell::string(claim.branch_class.as_str())),
        named_field(
            "expected-head",
            molten_preserves_shell::optional_ref_value(
                claim.expected_head.as_ref().map(molten_core::world_commit::WorldCommitRef::as_str),
            ),
        ),
        named_field("successor-head", molten_preserves_shell::string(claim.successor_head.as_str())),
        named_field("expected-generation", molten_preserves_shell::u64_value(claim.expected_generation)),
        named_field("successor-generation", molten_preserves_shell::u64_value(claim.successor_generation)),
        named_field("purpose", molten_preserves_shell::string(claim.purpose.as_str())),
        named_field("policy-ref", molten_preserves_shell::string(claim.policy_ref.as_str())),
        named_field(
            "source-heads",
            molten_preserves_shell::sequence(source_heads.into_iter().map(molten_preserves_shell::string).collect()),
        ),
    ])
}

fn world_head_state_value(state: &molten_core::world_head::WorldHeadState) -> preserves::IOValue {
    molten_preserves_shell::record(WORLD_HEAD_STATE_RECORD, vec![
        molten_preserves_shell::string(molten_core::world_head::WORLD_HEAD_TRANSITION_SCHEMA),
        named_field("branch-id", molten_preserves_shell::string(state.branch_id.as_str())),
        named_field("branch-class", molten_preserves_shell::string(state.branch_class.as_str())),
        named_field("head", molten_preserves_shell::string(state.head.as_str())),
        named_field("generation", molten_preserves_shell::u64_value(state.generation)),
        named_field("policy-ref", molten_preserves_shell::string(state.policy_ref.as_str())),
    ])
}

pub(super) fn named_field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record(label, vec![value])
}

pub(super) fn named_field_value(
    value: &preserves::Value<preserves::IOValue>,
    label: &str,
) -> molten_node_host::error::Result<preserves::Value<preserves::IOValue>> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected <{label} VALUE>")))?;
    Ok(fields[0].clone())
}

pub(super) fn artifact_ref(
    profile: &str,
    reference: &str,
) -> molten_node_host::error::Result<artifact_auth_core::ArtifactRef> {
    Ok(artifact_auth_core::ArtifactRef {
        profile: profile.to_string(),
        algorithm: artifact_auth_core::ALGORITHM_BLAKE3.to_string(),
        digest_hex: molten_preserves_shell::content_ref_hex(reference)?.to_string(),
    })
}

pub(super) fn required_u64(
    value: &preserves::Value<preserves::IOValue>,
    field: &str,
) -> molten_node_host::error::Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| {
            molten_node_host::error::Failure::invalid_harness(format!("u64 out of range for {field}: {error}"))
        })
}

pub(super) fn optional_u64_value(value: Option<u64>) -> preserves::IOValue {
    value.map_or_else(
        || molten_preserves_shell::record("none", Vec::new()),
        |value| molten_preserves_shell::record("some", vec![molten_preserves_shell::u64_value(value)]),
    )
}

pub(super) fn non_claims_value() -> preserves::IOValue {
    molten_preserves_shell::record("non-claims", vec![molten_preserves_shell::sequence(
        WORLD_HEAD_NON_CLAIMS.iter().map(molten_preserves_shell::string).collect(),
    )])
}

pub(super) fn reference_error(
    error: molten_core::world_head::WorldHeadReferenceError,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("invalid world-head reference: {error}"))
}

pub(super) fn world_commit_reference_error(
    error: molten_core::world_commit::WorldCommitReferenceError,
) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("invalid world commit reference: {error:?}"))
}
