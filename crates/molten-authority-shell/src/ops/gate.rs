use crate::*;

// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn grant_currentness(input: GrantCurrentnessInput<'_>) -> Result<GrantCurrentness> {
    kernel(molten_capability_authority_core::delegation::grant_currentness(input))
}

/// Admits a context against caller-supplied, context-independent facts: the expected principal,
/// minimum grant epoch and current key set never come from the context being judged.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn admit_context(input: ContextAdmissionInput<'_>) -> Result<Admission> {
    let context_value = packed(input.context_value)?;
    let revocation_values = packed_all(input.revocation_values)?;
    let admission = kernel(molten_capability_authority_core::delegation::admit_context(packed_admission_input(
        input,
        &context_value,
        &revocation_values,
    )))?;
    admission.try_map_value(|value| to_iovalue(&value))
}

/// Grant-scope admission for callers with no independent principal or key source (job DAG
/// admission). Its receipt always records `principal-and-key-currentness-not-claimed`, so a pass is
/// never evidence of caller identity or key currentness.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn admit_capability_scope(input: GrantScopeAdmissionInput<'_>) -> Result<Admission> {
    let context_value = packed(input.context_value)?;
    let revocation_values = packed_all(input.revocation_values)?;
    let admission = kernel(molten_capability_authority_core::delegation::admit_grant_scope(
        molten_capability_authority_core::delegation::GrantScopeAdmissionInput {
            context_value: &context_value,
            requested_capability: input.requested_capability,
            requested_scope: input.requested_scope,
            logical_time: input.logical_time,
            revocation_values: &revocation_values,
        },
    ))?;
    admission.try_map_value(|value| to_iovalue(&value))
}

// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn gatekeeper_resolve_live_ref(input: ContextAdmissionInput<'_>) -> Result<LiveRef> {
    let context_value = packed(input.context_value)?;
    let revocation_values = packed_all(input.revocation_values)?;
    let live_ref = kernel(molten_capability_authority_core::delegation::gatekeeper_resolve_live_ref(
        packed_admission_input(input, &context_value, &revocation_values),
    ))?;
    live_ref.try_map_value(|value| to_iovalue(&value))
}

pub fn replay_verify_receipt(receipt: &Receipt, context_value: &IoValue) -> Result<()> {
    kernel(molten_capability_authority_core::delegation::replay_verify_receipt(
        receipt,
        &packed(context_value)?,
    ))
}

/// Removes assertions bound to the revoked authority object once the revocation is effective; see
/// the kernel function for which target kinds sweep bound assertions.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn cleanup_for_revocation(
    assertions: &[RuntimeAssertion],
    revocation_value: &IoValue,
    logical_time: u64,
) -> Result<(Vec<RuntimeAssertion>, Receipt)> {
    let (remaining, receipt) = kernel(molten_capability_authority_core::delegation::cleanup_for_revocation(
        assertions,
        &packed(revocation_value)?,
        logical_time,
        |assertion: &RuntimeAssertion| {
            molten_capability_authority_core::delegation::bound_principal_ref(assertion.value.as_packed())
        },
    ))?;
    Ok((remaining, receipt.try_map_value(|value| to_iovalue(&value))?))
}

fn packed_admission_input<'a>(
    input: ContextAdmissionInput<'a>,
    context_value: &'a PackedValue,
    revocation_values: &'a [PackedValue],
) -> molten_capability_authority_core::delegation::ContextAdmissionInput<'a> {
    molten_capability_authority_core::delegation::ContextAdmissionInput {
        context_value,
        expected_principal_ref: input.expected_principal_ref,
        requested_capability: input.requested_capability,
        requested_scope: input.requested_scope,
        logical_time: input.logical_time,
        minimum_epoch: input.minimum_epoch,
        current_key_refs: input.current_key_refs,
        revocation_values,
    }
}
