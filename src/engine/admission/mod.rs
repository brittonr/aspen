//! Runtime admission: the pure capability/deny-rule policy of
//! `molten_runtime_admission_core::ingress`, bound to the canonical `RuntimeValue` in the dataspace
//! kernel, which also projects runtime steps into requests.

pub use molten_dataspace_core::ingress::AdmissionAction;
pub use molten_dataspace_core::ingress::AdmissionDecision;
pub use molten_dataspace_core::ingress::AdmissionDenyRule;
pub use molten_dataspace_core::ingress::AdmissionPolicy;
pub use molten_dataspace_core::ingress::AdmissionRequest;
pub use molten_dataspace_core::ingress::CapabilityAuthorization;
pub use molten_dataspace_core::ingress::CapabilityContext;
pub use molten_dataspace_core::ingress::CapabilityGrant;
