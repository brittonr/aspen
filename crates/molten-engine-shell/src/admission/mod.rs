//! Runtime admission: the pure capability/deny-rule policy of
//! `molten_runtime_admission_core::ingress`, bound to the canonical `RuntimeValue` in the dataspace
//! kernel, which also projects runtime steps into requests.

pub use molten_dataspace_core::ingress::CapabilityAuthorization;
pub use molten_dataspace_core::ingress::CapabilityContext;
pub use molten_dataspace_core::ingress::CapabilityGrant;
pub use molten_dataspace_core::ingress::DenyRule;
pub use molten_dataspace_core::ingress::GateAction;
pub use molten_dataspace_core::ingress::GateDecision;
pub use molten_dataspace_core::ingress::GatePolicy;
pub use molten_dataspace_core::ingress::GateRequest;
