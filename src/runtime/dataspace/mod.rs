//! Dataspace shell. The dataspace state machine lives in the `no_std` dataspace kernel; this module
//! keeps its public paths and the `std` pieces: the bounded cache shell, routing traces and the
//! Syndicate reference harness.

pub use molten_dataspace_core::dataspace::LocalAdapter;
pub use molten_dataspace_core::dataspace::LocalDelivery;
pub use molten_dataspace_core::dataspace::LocalRoute;
pub use molten_dataspace_core::dataspace::LocalRouteMatch;
pub use molten_dataspace_core::dataspace::RuntimeRecordedEffectTransition;
pub use molten_dataspace_core::dataspace::RuntimeScopeCleanup;
pub use molten_dataspace_core::dataspace::RuntimeSnapshot;
pub use molten_dataspace_core::dataspace::RuntimeState;
pub use molten_dataspace_core::dataspace::SERVICE_DEMAND_SCHEMA;
pub use molten_dataspace_core::dataspace::ServiceDemandAssertion;
pub use molten_dataspace_core::dataspace::ServiceDemandKind;
pub use molten_dataspace_core::dataspace::ServiceDemandSet;
pub use molten_dataspace_core::dataspace::recorded_effect_response_transition;

pub mod cache;

mod routing;
mod syndicate;
pub use routing::LocalAdapterRouting;
pub use syndicate::FlowControlReceipt;
pub use syndicate::ParityReceipt;
pub use syndicate::ReferenceHarness;
pub use syndicate::ReferenceRun;
pub use syndicate::ResourceBudget;
pub use syndicate::TraceEvidence;
pub use syndicate::run_reference_harness;

#[cfg(test)]
mod tests;
