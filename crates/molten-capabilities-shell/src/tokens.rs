type IoValue = preserves::IOValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

pub use molten_capability_authority_core::credential::tokens::GrantProofset;
pub use molten_capability_authority_core::credential::tokens::GrantRequest;
pub use molten_capability_authority_core::credential::tokens::GrantToken;
pub use molten_capability_authority_core::credential::tokens::UcanVerificationChecks;
pub use molten_capability_authority_core::credential::tokens::UcanVerificationInput;
pub use molten_capability_authority_core::credential::tokens::grant_taxonomy;

pub type CapabilityAdmissionReceipt =
    molten_capability_authority_core::credential::tokens::GrantAdmissionReceipt<preserves::IOValue>;
pub type UcanVerificationReceipt =
    molten_capability_authority_core::credential::tokens::UcanVerificationReceipt<preserves::IOValue>;

fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(molten_actions::authority_kernel_failure)
}

fn to_iovalue(value: &molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

pub fn capability_token_value(token: &GrantToken) -> Result<IoValue> {
    to_iovalue(&kernel(molten_capability_authority_core::credential::tokens::grant_token_value(token))?)
}

pub fn capability_proofset_value(proofset: &GrantProofset) -> Result<IoValue> {
    to_iovalue(&kernel(molten_capability_authority_core::credential::tokens::grant_proofset_value(proofset))?)
}

pub fn admit_capability(proofset: &GrantProofset, request: &GrantRequest) -> Result<CapabilityAdmissionReceipt> {
    let receipt = kernel(molten_capability_authority_core::credential::tokens::admit_grant(proofset, request))?;
    receipt.try_map_value(|value| to_iovalue(&value))
}

pub fn ucan_verification_receipt(input: &UcanVerificationInput) -> Result<UcanVerificationReceipt> {
    let receipt = kernel(molten_capability_authority_core::credential::tokens::ucan_verification_receipt(input))?;
    receipt.try_map_value(|value| to_iovalue(&value))
}

pub fn parse_ucan_verification_receipt_value(value: &IoValue) -> Result<UcanVerificationReceipt> {
    let packed = molten_preserves_shell::packed_from_iovalue(value)?;
    let receipt =
        kernel(molten_capability_authority_core::credential::tokens::parse_ucan_verification_receipt_value(&packed))?;
    receipt.try_map_value(|_| Ok(value.clone()))
}

pub fn imported_token_authority_denial(token_ref: &str, operation: &str) -> Result<CapabilityAdmissionReceipt> {
    let receipt =
        kernel(molten_capability_authority_core::credential::tokens::imported_token_denial(token_ref, operation))?;
    receipt.try_map_value(|value| to_iovalue(&value))
}

#[cfg(test)]
mod tests;
