pub use molten_capability_authority_core::credential::tokens::GrantProofset;
pub use molten_capability_authority_core::credential::tokens::GrantRequest;
pub use molten_capability_authority_core::credential::tokens::GrantToken;
pub use molten_capability_authority_core::credential::tokens::ImportedTokenDenialInput;
pub use molten_capability_authority_core::credential::tokens::UcanVerificationChecks;
pub use molten_capability_authority_core::credential::tokens::UcanVerificationInput;
pub use molten_capability_authority_core::credential::tokens::grant_taxonomy;

pub type CapabilityAdmissionReceipt =
    molten_capability_authority_core::credential::tokens::GrantAdmissionReceipt<preserves::IOValue>;
pub type UcanVerificationReceipt =
    molten_capability_authority_core::credential::tokens::UcanVerificationReceipt<preserves::IOValue>;
