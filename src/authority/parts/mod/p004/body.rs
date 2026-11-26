
fn revocation_hits_context(revocation: &Revocation, context: &Context, logical_time: u64) -> bool {
    revocation.effective_at <= logical_time
        && (revocation.target_ref == context.context_ref
            || revocation.target_ref == context.subject_ref
            || context.delegation_refs.iter().any(|delegation| delegation == &revocation.target_ref)
            || context.key_refs.iter().any(|key| key == &revocation.target_ref)
            || context.capabilities.iter().any(|capability| {
                capability_ref(&context.subject_ref, capability)
                    .is_ok_and(|capability_ref| capability_ref == revocation.target_ref)
            }))
}


fn capability_ref(subject_ref: &str, capability: &Capability) -> Result<String> {
    canonical_hash(&record("authority-capability-ref", vec![string(subject_ref), capability_value(capability)]))
}

fn validate_identity_type(identity_type: &str) -> Result<()> {
    molten_capability_authority_core::authority::validate_identity_type(identity_type).map_err(authority_kernel_failure)
}

fn validate_revocation_target(target_kind: &str) -> Result<()> {
    molten_capability_authority_core::authority::validate_revocation_target(target_kind)
        .map_err(authority_kernel_failure)
}

fn validate_capability(capability: &Capability) -> Result<()> {
    molten_capability_authority_core::authority::validate_capability(capability).map_err(authority_kernel_failure)
}

fn validate_non_empty(value: &str, field: &'static str) -> Result<()> {
    molten_capability_authority_core::authority::validate_non_empty(value, field).map_err(authority_kernel_failure)
}

fn validate_refs(refs: &[String], field: &'static str) -> Result<()> {
    molten_capability_authority_core::authority::validate_refs(refs, field).map_err(authority_kernel_failure)
}
