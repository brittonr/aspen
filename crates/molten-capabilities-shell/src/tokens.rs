type IoValue = preserves::IOValue;
type Result<T, E = molten_node_host::error::Failure> = core::result::Result<T, E>;

pub use molten_capability_authority_core::credential::tokens::CapabilityProofset;
pub use molten_capability_authority_core::credential::tokens::CapabilityRequest;
pub use molten_capability_authority_core::credential::tokens::CapabilityToken;
pub use molten_capability_authority_core::credential::tokens::UcanVerificationChecks;
pub use molten_capability_authority_core::credential::tokens::UcanVerificationInput;
pub use molten_capability_authority_core::credential::tokens::capability_taxonomy;

pub type CapabilityAdmissionReceipt =
    molten_capability_authority_core::credential::tokens::CapabilityAdmissionReceipt<preserves::IOValue>;
pub type UcanVerificationReceipt =
    molten_capability_authority_core::credential::tokens::UcanVerificationReceipt<preserves::IOValue>;

fn kernel<T>(result: molten_capability_authority_core::denial::Result<T>) -> Result<T> {
    result.map_err(molten_actions::authority_kernel_failure)
}

fn shell_value(value: &molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    molten_preserves_shell::iovalue_from_packed(value)
}

pub fn capability_token_value(token: &CapabilityToken) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::credential::tokens::capability_token_value(token))?)
}

pub fn capability_proofset_value(proofset: &CapabilityProofset) -> Result<IoValue> {
    shell_value(&kernel(molten_capability_authority_core::credential::tokens::capability_proofset_value(proofset))?)
}

pub fn admit_capability(
    proofset: &CapabilityProofset,
    request: &CapabilityRequest,
) -> Result<CapabilityAdmissionReceipt> {
    let receipt = kernel(molten_capability_authority_core::credential::tokens::admit_capability(proofset, request))?;
    receipt.try_map_value(|value| shell_value(&value))
}

pub fn ucan_verification_receipt(input: &UcanVerificationInput) -> Result<UcanVerificationReceipt> {
    let receipt = kernel(molten_capability_authority_core::credential::tokens::ucan_verification_receipt(input))?;
    receipt.try_map_value(|value| shell_value(&value))
}

pub fn parse_ucan_verification_receipt_value(value: &IoValue) -> Result<UcanVerificationReceipt> {
    let packed = molten_preserves_shell::packed_from_iovalue(value)?;
    let receipt =
        kernel(molten_capability_authority_core::credential::tokens::parse_ucan_verification_receipt_value(&packed))?;
    receipt.try_map_value(|_| Ok(value.clone()))
}

pub fn imported_token_authority_denial(token_ref: &str, operation: &str) -> Result<CapabilityAdmissionReceipt> {
    let receipt = kernel(molten_capability_authority_core::credential::tokens::imported_token_authority_denial(
        token_ref, operation,
    ))?;
    receipt.try_map_value(|value| shell_value(&value))
}

#[cfg(test)]
mod tests;
