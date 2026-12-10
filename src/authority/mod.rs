#![cfg_attr(
    molten_nightly,
    allow(
        tigerstyle::excessive_file_length,
        reason = "the compatibility authority module keeps generated Preserves parsing parts stable during nominal admission"
    )
)]

pub mod nominal;
#[cfg(test)]
mod parity;
#[cfg(test)]
mod tests;

/// Converts a capability-authority kernel denial into the shell failure it always was: every
/// kernel variant is classified as an invalid-harness denial whose `Display` is the shell's
/// pre-extraction message.
pub(crate) fn authority_kernel_failure(
    error: molten_capability_authority_core::denial::AuthorityError,
) -> crate::error::Failure {
    crate::error::Failure::from_kernel(error)
}

type IoValue = preserves::IOValue;
type PackedValue = molten_preserves_core::model::PackedValue;
type Result<T, E = crate::error::Failure> = core::result::Result<T, E>;
type RuntimeAssertion = crate::runtime::RuntimeAssertion;

pub use molten_capability_authority_core::delegation::AuthorityGrantCurrentness;
pub use molten_capability_authority_core::delegation::CAPABILITY_SCOPE_NON_CLAIM;
pub use molten_capability_authority_core::delegation::Capability;
pub use molten_capability_authority_core::delegation::ContextValueInput;
pub use molten_capability_authority_core::delegation::IdentityValueInput;
pub use molten_capability_authority_core::delegation::ReceiptValueInput;
pub use molten_capability_authority_core::delegation::RevocationValueInput;

pub type Identity = molten_capability_authority_core::delegation::Identity<preserves::IOValue>;
pub type Context = molten_capability_authority_core::delegation::Context<preserves::IOValue>;
pub type Revocation = molten_capability_authority_core::delegation::Revocation<preserves::IOValue>;
pub type Receipt = molten_capability_authority_core::delegation::Receipt<preserves::IOValue>;
pub type Admission = molten_capability_authority_core::delegation::Admission<preserves::IOValue>;
pub type LiveRef = molten_capability_authority_core::delegation::LiveRef<preserves::IOValue>;
pub type AuthorityGrantCurrentnessInput<'a> =
    molten_capability_authority_core::delegation::AuthorityGrantCurrentnessInput<'a, preserves::IOValue>;
/// Caller-independent facts for [`admit_authority`] and [`gatekeeper_resolve_live_ref`]; see the
/// kernel type for the trust rule.
pub type AuthorityAdmissionInput<'a> =
    molten_capability_authority_core::delegation::AuthorityAdmissionInput<'a, preserves::IOValue>;

fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(authority_kernel_failure)
}

fn packed(value: &IoValue) -> Result<PackedValue> {
    crate::preserves_rail::packed_from_iovalue(value)
}

fn packed_all(values: &[IoValue]) -> Result<Vec<PackedValue>> {
    values.iter().map(packed).collect()
}

fn shell_value(value: &PackedValue) -> Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(value)
}

pub fn identity_value(input: IdentityValueInput<'_>) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::delegation::identity_value(input))?)
}

pub fn parse_identity(value: &IoValue) -> Result<Identity> {
    let identity = kernel(molten_capability_authority_core::delegation::parse_identity(&packed(value)?))?;
    identity.try_map_value(|_| Ok(value.clone()))
}

pub fn context_value(input: ContextValueInput<'_>) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::delegation::context_value(input))?)
}

pub fn parse_context(value: &IoValue) -> Result<Context> {
    let context = kernel(molten_capability_authority_core::delegation::parse_context(&packed(value)?))?;
    context.try_map_value(|_| Ok(value.clone()))
}

pub fn revocation_value(input: RevocationValueInput<'_>) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::delegation::revocation_value(input))?)
}

pub fn parse_revocation(value: &IoValue) -> Result<Revocation> {
    let revocation = kernel(molten_capability_authority_core::delegation::parse_revocation(&packed(value)?))?;
    revocation.try_map_value(|_| Ok(value.clone()))
}

pub fn receipt_value(input: ReceiptValueInput<'_>) -> Result<IoValue> {
    shell_value(&molten_capability_authority_core::delegation::receipt_value(input))
}

// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn authority_grant_currentness(input: AuthorityGrantCurrentnessInput<'_>) -> Result<AuthorityGrantCurrentness> {
    kernel(molten_capability_authority_core::delegation::authority_grant_currentness(input))
}

/// Admits a context against caller-supplied, context-independent facts: the expected principal,
/// minimum grant epoch and current key set never come from the context being judged.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn admit_authority(input: AuthorityAdmissionInput<'_>) -> Result<Admission> {
    let context_value = packed(input.context_value)?;
    let revocation_values = packed_all(input.revocation_values)?;
    let admission = kernel(molten_capability_authority_core::delegation::admit_authority(packed_admission_input(
        input,
        &context_value,
        &revocation_values,
    )))?;
    admission.try_map_value(|value| shell_value(&value))
}

/// Capability-scope admission for callers with no independent principal or key source (job DAG
/// admission). Its receipt always records `principal-and-key-currentness-not-claimed`, so a pass is
/// never evidence of caller identity or key currentness.
// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn admit_capability_scope(
    context_value: &IoValue,
    requested_capability: &str,
    requested_scope: &str,
    logical_time: u64,
    revocation_values: &[IoValue],
) -> Result<Admission> {
    let admission = kernel(molten_capability_authority_core::delegation::admit_capability_scope(
        &packed(context_value)?,
        requested_capability,
        requested_scope,
        logical_time,
        &packed_all(revocation_values)?,
    ))?;
    admission.try_map_value(|value| shell_value(&value))
}

// r[impl molten.authority.independent_currentness_and_revocation_bounds]
pub fn gatekeeper_resolve_live_ref(input: AuthorityAdmissionInput<'_>) -> Result<LiveRef> {
    let context_value = packed(input.context_value)?;
    let revocation_values = packed_all(input.revocation_values)?;
    let live_ref = kernel(molten_capability_authority_core::delegation::gatekeeper_resolve_live_ref(
        packed_admission_input(input, &context_value, &revocation_values),
    ))?;
    live_ref.try_map_value(|value| shell_value(&value))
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
            molten_capability_authority_core::delegation::bound_authority_ref(assertion.value.as_packed())
        },
    ))?;
    Ok((remaining, receipt.try_map_value(|value| shell_value(&value))?))
}

fn packed_admission_input<'a>(
    input: AuthorityAdmissionInput<'a>,
    context_value: &'a PackedValue,
    revocation_values: &'a [PackedValue],
) -> molten_capability_authority_core::delegation::AuthorityAdmissionInput<'a> {
    molten_capability_authority_core::delegation::AuthorityAdmissionInput {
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
