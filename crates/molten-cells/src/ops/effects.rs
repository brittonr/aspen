use super::*;

pub(super) const ENTRY_REF_REQUIRED_CHECKS: [&str; 7] = [
    "typed-durable-ref",
    "schema-identity-binding",
    "producer-artifact-binding",
    "retention-binding",
    "provenance-binding",
    "decoder-artifact-admission",
    "handle-not-authority",
];

pub(super) struct ScopeParts {
    pub(super) manifest: String,
    pub(super) run: String,
    pub(super) session: String,
    pub(super) turn: String,
    pub(super) scope: EffectScope,
    pub(super) evidence: Vec<String>,
}

pub(super) fn effect_evidence(input: EffectEvidenceInput<'_>) -> Result<EffectEvidence> {
    validate_operation(input.operation)?;
    let parts = scope_parts(&input)?;
    let handler = binding(&input, &parts)?;
    let handler_binding_ref = canonical_hash(&handler)?;
    let handle = handle(&input, &parts, &handler_binding_ref)?;
    let handle_ref = canonical_hash(&handle)?;
    let validation = validate_handle_for_request(&handler, &handle, &molten_actions::EffectHandleRequest {
        kind: ADAPTER_KIND_STORAGE,
        operation: input.operation,
        run_ref: &parts.run,
        session_ref: &parts.session,
        actor_ref: Some(&input.admission.actor_ref),
        turn_ref: Some(&parts.turn),
        policy_ref: &input.admission.policy_ref,
        capability_context_ref: &input.admission.capability_ref,
        context_ref: None,
        resource_refs: &input.admission.resource_refs,
        logical_time: 0,
        remote_use: input.remote_use,
        revoked_refs: &[],
    })?;
    if validation.handler_binding_ref != handler_binding_ref || validation.handle_ref != handle_ref {
        return Err(Failure::invalid_harness("typed storage handle validation ref mismatch"));
    }
    debug_assert_eq!(validation.handler_binding_ref, handler_binding_ref);
    debug_assert_eq!(validation.handle_ref, handle_ref);
    Ok(EffectEvidence {
        manifest_ref: parts.manifest,
        handler_binding_ref,
        handle_ref,
    })
}

pub(super) fn scope_parts(input: &EffectEvidenceInput<'_>) -> Result<ScopeParts> {
    let operations = [input.operation.to_string()];
    let manifest = effect_manifest_value(EffectManifestInput {
        producer_ref: input.producer_ref,
        namespace: input.namespace,
        schema_ref: input.schema_ref,
        operations: &operations,
    })?;
    let manifest = canonical_hash(&manifest)?;
    let run = canonical_hash(&record("typed-storage-run", vec![string(input.namespace), string(input.schema_ref)]))?;
    let session = canonical_hash(&record("typed-storage-session", vec![
        string(input.namespace),
        string(&input.admission.policy_ref),
        string(&input.admission.capability_ref),
    ]))?;
    let turn = canonical_hash(&record("typed-storage-operation", vec![
        string(input.operation),
        string(input.namespace),
        string(input.key),
        string(input.schema_ref),
    ]))?;
    let scope = EffectScope {
        run_ref: run.clone(),
        session_ref: session.clone(),
        actor_ref: Some(input.admission.actor_ref.clone()),
        turn_ref: Some(turn.clone()),
    };
    let mut evidence = vec![manifest.clone()];
    evidence.extend(input.admission.evidence_refs.clone());
    debug_assert!(!manifest.is_empty());
    debug_assert!(!evidence.is_empty());
    Ok(ScopeParts {
        manifest,
        run,
        session,
        turn,
        scope,
        evidence,
    })
}

pub(super) fn binding(input: &EffectEvidenceInput<'_>, parts: &ScopeParts) -> Result<IoValue> {
    let adapter_ref =
        canonical_hash(&record("typed-storage-redb-adapter", vec![string(input.namespace), string(input.schema_ref)]))?;
    handler_binding_value(&molten_actions::HandlerBindingInput {
        profile: STORAGE_HANDLER_PROFILE_REDB.to_string(),
        scope: parts.scope.clone(),
        adapter_kind: ADAPTER_KIND_STORAGE.to_string(),
        adapter_ref,
        executor_preflight_ref: None,
        policy_ref: input.admission.policy_ref.clone(),
        capability_context_ref: input.admission.capability_ref.clone(),
        context_ref: None,
        resource_refs: input.admission.resource_refs.clone(),
        operations: vec![input.operation.to_string()],
        evidence_refs: parts.evidence.clone(),
    })
}

pub(super) fn handle(
    input: &EffectEvidenceInput<'_>,
    parts: &ScopeParts,
    handler_binding_ref: &str,
) -> Result<IoValue> {
    effect_handle_value(&molten_actions::EffectHandleInput {
        kind: ADAPTER_KIND_STORAGE.to_string(),
        scope: parts.scope.clone(),
        handler_binding_ref: handler_binding_ref.to_string(),
        operations: vec![input.operation.to_string()],
        capability_context_ref: input.admission.capability_ref.clone(),
        context_ref: None,
        resource_refs: input.admission.resource_refs.clone(),
        not_before: Some(0),
        expires_at: None,
        revocation_refs: Vec::new(),
        transfer: molten_actions::TRANSFER_LOCAL_ONLY.to_string(),
        parent_handle_ref: None,
        evidence_refs: parts.evidence.clone(),
    })
}
