use crate::*;

pub fn identity_value(input: IdentityValueInput<'_>) -> Result<IoValue> {
    to_iovalue(&kernel(molten_capability_authority_core::delegation::identity_value(input))?)
}

pub fn parse_identity(value: &IoValue) -> Result<Identity> {
    let identity = kernel(molten_capability_authority_core::delegation::parse_identity(&packed(value)?))?;
    identity.try_map_value(|_| Ok(value.clone()))
}

pub fn context_value(input: ContextValueInput<'_>) -> Result<IoValue> {
    to_iovalue(&kernel(molten_capability_authority_core::delegation::context_value(input))?)
}

pub fn parse_context(value: &IoValue) -> Result<Context> {
    let context = kernel(molten_capability_authority_core::delegation::parse_context(&packed(value)?))?;
    context.try_map_value(|_| Ok(value.clone()))
}

pub fn revocation_value(input: RevocationValueInput<'_>) -> Result<IoValue> {
    to_iovalue(&kernel(molten_capability_authority_core::delegation::revocation_value(input))?)
}

pub fn parse_revocation(value: &IoValue) -> Result<Revocation> {
    let revocation = kernel(molten_capability_authority_core::delegation::parse_revocation(&packed(value)?))?;
    revocation.try_map_value(|_| Ok(value.clone()))
}

pub fn receipt_value(input: ReceiptValueInput<'_>) -> Result<IoValue> {
    to_iovalue(&molten_capability_authority_core::delegation::receipt_value(input))
}
