//! Runtime admission: the pure capability/deny-rule policy of
//! `molten_runtime_admission_core::ingress`, bound to the canonical `RuntimeValue` in the dataspace
//! kernel, which also projects runtime steps into requests.

pub use molten_dataspace_core::admission::AdmissionAction;
pub use molten_dataspace_core::admission::AdmissionDecision;
pub use molten_dataspace_core::admission::AdmissionDenyRule;
pub use molten_dataspace_core::admission::AdmissionPolicy;
pub use molten_dataspace_core::admission::AdmissionRequest;
pub use molten_dataspace_core::admission::CapabilityAuthorization;
pub use molten_dataspace_core::admission::CapabilityContext;
pub use molten_dataspace_core::admission::CapabilityGrant;
