type IoValue = preserves::IOValue;

pub use molten_capability_authority_core::credential::claim::RequestInput;
pub use molten_capability_authority_core::credential::claim::Statement;
pub use molten_capability_authority_core::credential::claim::SubjectSelector;

pub type AdmissionInput = molten_capability_authority_core::credential::claim::AdmissionInput<IoValue>;
pub type Admission = molten_capability_authority_core::credential::claim::Admission<IoValue>;
pub type UseInput = molten_capability_authority_core::credential::claim::UseInput<IoValue>;
pub type UseDecision = molten_capability_authority_core::credential::claim::UseDecision<IoValue>;
pub type PeerDiagnosticInput = molten_capability_authority_core::credential::claim::PeerDiagnosticInput<IoValue>;
pub type PeerDiagnostic = molten_capability_authority_core::credential::claim::PeerDiagnostic<IoValue>;
