use super::*;

pub fn world_head_artifact_statement(
    claim: &CanonicalWorldHeadClaim,
    input: WorldHeadArtifactAuthInput<'_>,
) -> Result<(ArtifactStatement, WorldHeadStatementRef)> {
    let statement = ArtifactStatement {
        schema: STATEMENT_SCHEMA_V1.to_string(),
        scope: world_head_authentication_scope(claim)?,
        producer_id: input.producer_id.to_string(),
        key_id: input.key_id.to_string(),
        key_identity: input.key_identity,
    };
    let statement_identity = artifact_auth_core::statement_identity(&statement)
        .map_err(|_| Failure::invalid_harness("world-head Artifact Auth statement is invalid"))?;
    let statement_ref = WorldHeadStatementRef::new(format!("blake3:{statement_identity}")).map_err(reference_error)?;
    Ok((statement, statement_ref))
}

pub fn canonical_world_head_state(state: &WorldHeadState) -> Result<(String, Vec<u8>)> {
    let value = world_head_state_value(state);
    let bytes = crate::codec::canonical_bytes(&value)?;
    let state_ref = crate::codec::content_ref_from_bytes(&bytes);
    Ok((state_ref, bytes))
}

pub fn parse_canonical_world_head_state(bytes: &[u8]) -> Result<WorldHeadState> {
    let decoded = crate::codec::strict_canonical_decode(bytes)?;
    let fields =
        crate::codec::simple_record_fields(&decoded.value, WORLD_HEAD_STATE_RECORD, WORLD_HEAD_STATE_FIELD_COUNT)?;
    let schema = crate::codec::required_string_field(&fields[0], "world-head state schema")?;
    if schema != WORLD_HEAD_TRANSITION_SCHEMA {
        return Err(Failure::invalid_harness("unsupported world-head state schema"));
    }
    let state = WorldHeadState {
        branch_id: WorldBranchId::new(crate::codec::required_string_field(
            &named_field_value(&fields[1], "branch-id")?,
            "world-head state branch",
        )?)
        .map_err(reference_error)?,
        branch_class: WorldBranchClass::parse(&crate::codec::required_string_field(
            &named_field_value(&fields[2], "branch-class")?,
            "world-head state class",
        )?)
        .map_err(reference_error)?,
        head: WorldCommitRef::new(crate::codec::required_content_ref_string(
            &named_field_value(&fields[3], "head")?,
            "world-head state head",
        )?)
        .map_err(world_commit_reference_error)?,
        generation: required_u64(&named_field_value(&fields[4], "generation")?, "world-head state generation")?,
        policy_ref: WorldHeadPolicyRef::new(crate::codec::required_content_ref_string(
            &named_field_value(&fields[5], "policy-ref")?,
            "world-head state policy",
        )?)
        .map_err(reference_error)?,
    };
    let (_, canonical) = canonical_world_head_state(&state)?;
    if canonical != decoded.canonical_bytes {
        return Err(Failure::invalid_harness("world-head state bytes are not canonical"));
    }
    Ok(state)
}

pub fn canonical_world_head_conflict(conflict: &WorldHeadConflictSet) -> Result<CanonicalWorldHeadConflict> {
    let members = conflict
        .members
        .iter()
        .map(|member| {
            crate::codec::record("conflict-member", vec![
                crate::codec::string(member.claim_ref.as_str()),
                crate::codec::string(member.successor_head.as_str()),
            ])
        })
        .collect::<Vec<_>>();
    let value = crate::codec::record(WORLD_HEAD_CONFLICT_RECORD, vec![
        crate::codec::string(WORLD_HEAD_CONFLICT_SCHEMA),
        named_field("branch-id", crate::codec::string(conflict.branch_id.as_str())),
        named_field("expected-head", crate::codec::string(conflict.expected_head.as_str())),
        named_field("expected-generation", crate::codec::u64_value(conflict.expected_generation)),
        named_field("members", crate::codec::sequence(members)),
        named_field("conflict-ref", crate::codec::string(&conflict.conflict_ref)),
        non_claims_value(),
    ]);
    crate::codec::validate_boundary_schema(&value, &WORLD_HEAD_CONFLICT_BOUNDARY_SCHEMA)?;
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalWorldHeadConflict {
        conflict_ref: crate::codec::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub fn canonical_world_head_transition_receipt(
    input: &WorldHeadTransitionReceiptInput<'_>,
) -> Result<CanonicalWorldHeadTransitionReceipt> {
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
        return Err(Failure::invalid_harness("unknown world-head receipt decision"));
    }
    let (before_head, before_generation, after_head, after_generation, currentness) =
        input
            .plan
            .map_or((None, None, None, None, WorldHeadCurrentnessClass::WholeStoreRollbackUnproven), |plan| {
                (
                    plan.before.as_ref().map(|state| state.head.as_str()),
                    plan.before.as_ref().map(|state| state.generation),
                    Some(plan.after.head.as_str()),
                    Some(plan.after.generation),
                    plan.currentness,
                )
            });
    let value = crate::codec::record(WORLD_HEAD_TRANSITION_RECEIPT_RECORD, vec![
        crate::codec::string(WORLD_HEAD_TRANSITION_SCHEMA),
        named_field("decision", crate::codec::string(input.decision)),
        named_field("claim-ref", crate::codec::string(input.claim_ref.as_str())),
        named_field("statement-ref", crate::codec::string(input.statement_ref.as_str())),
        named_field("authentication-decision-ref", crate::codec::string(input.authentication_decision_ref)),
        named_field("authority-ref", crate::codec::string(input.authority_ref)),
        named_field("before-head", crate::codec::optional_ref_value(before_head)),
        named_field("before-generation", optional_u64_value(before_generation)),
        named_field("after-head", crate::codec::optional_ref_value(after_head)),
        named_field("after-generation", optional_u64_value(after_generation)),
        named_field("currentness", crate::codec::string(currentness.as_str())),
        named_field("issues", crate::codec::sequence(input.issue_codes.iter().map(crate::codec::string).collect())),
        non_claims_value(),
    ]);
    crate::codec::validate_boundary_schema(&value, &WORLD_HEAD_TRANSITION_RECEIPT_BOUNDARY_SCHEMA)?;
    let bytes = crate::codec::canonical_bytes(&value)?;
    Ok(CanonicalWorldHeadTransitionReceipt {
        receipt_ref: crate::codec::content_ref_from_bytes(&bytes),
        value,
        bytes,
    })
}

pub(super) fn world_head_claim_value(claim: &WorldHeadClaim) -> IOValue {
    let mut source_heads = claim.source_heads.iter().map(WorldCommitRef::as_str).collect::<Vec<_>>();
    source_heads.sort_unstable();
    crate::codec::record(WORLD_HEAD_CLAIM_RECORD, vec![
        crate::codec::string(WORLD_HEAD_CLAIM_SCHEMA),
        named_field("branch-id", crate::codec::string(claim.branch_id.as_str())),
        named_field("branch-class", crate::codec::string(claim.branch_class.as_str())),
        named_field(
            "expected-head",
            crate::codec::optional_ref_value(claim.expected_head.as_ref().map(WorldCommitRef::as_str)),
        ),
        named_field("successor-head", crate::codec::string(claim.successor_head.as_str())),
        named_field("expected-generation", crate::codec::u64_value(claim.expected_generation)),
        named_field("successor-generation", crate::codec::u64_value(claim.successor_generation)),
        named_field("purpose", crate::codec::string(claim.purpose.as_str())),
        named_field("policy-ref", crate::codec::string(claim.policy_ref.as_str())),
        named_field(
            "source-heads",
            crate::codec::sequence(source_heads.into_iter().map(crate::codec::string).collect()),
        ),
    ])
}

fn world_head_state_value(state: &WorldHeadState) -> IOValue {
    crate::codec::record(WORLD_HEAD_STATE_RECORD, vec![
        crate::codec::string(WORLD_HEAD_TRANSITION_SCHEMA),
        named_field("branch-id", crate::codec::string(state.branch_id.as_str())),
        named_field("branch-class", crate::codec::string(state.branch_class.as_str())),
        named_field("head", crate::codec::string(state.head.as_str())),
        named_field("generation", crate::codec::u64_value(state.generation)),
        named_field("policy-ref", crate::codec::string(state.policy_ref.as_str())),
    ])
}

pub(super) fn named_field(label: &'static str, value: IOValue) -> IOValue {
    crate::codec::record(label, vec![value])
}

pub(super) fn named_field_value(value: &preserves::Value<IOValue>, label: &str) -> Result<preserves::Value<IOValue>> {
    let fields = value
        .collect_simple_record(label, Some(1))
        .ok_or_else(|| Failure::invalid_harness(format!("expected <{label} VALUE>")))?;
    Ok(fields[0].clone())
}

pub(super) fn artifact_ref(profile: &str, reference: &str) -> Result<ArtifactRef> {
    Ok(ArtifactRef {
        profile: profile.to_string(),
        algorithm: ALGORITHM_BLAKE3.to_string(),
        digest_hex: crate::codec::content_ref_hex(reference)?.to_string(),
    })
}

pub(super) fn required_u64(value: &preserves::Value<IOValue>, field: &str) -> Result<u64> {
    value
        .as_u64()
        .ok_or_else(|| Failure::invalid_harness(format!("expected u64 for {field}")))?
        .map_err(|error| Failure::invalid_harness(format!("u64 out of range for {field}: {error}")))
}

pub(super) fn optional_u64_value(value: Option<u64>) -> IOValue {
    value.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |value| crate::codec::record("some", vec![crate::codec::u64_value(value)]),
    )
}

pub(super) fn non_claims_value() -> IOValue {
    crate::codec::record("non-claims", vec![crate::codec::sequence(
        WORLD_HEAD_NON_CLAIMS.iter().map(crate::codec::string).collect(),
    )])
}

pub(super) fn reference_error(error: molten_core::world_head::WorldHeadReferenceError) -> Failure {
    Failure::invalid_harness(format!("invalid world-head reference: {error}"))
}

pub(super) fn world_commit_reference_error(error: molten_core::world_commit::WorldCommitReferenceError) -> Failure {
    Failure::invalid_harness(format!("invalid world commit reference: {error:?}"))
}
