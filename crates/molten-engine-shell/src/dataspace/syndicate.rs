// The Syndicate reference harness: a `std` shell over the `syndicate` crate that replays runtime
// steps against the kernel dataspace and records parity, trace and flow-control receipts.

mod assertions;
mod harness;
mod runner;

pub use self::harness::FlowControlReceipt;
pub use self::harness::ParityReceipt;
pub use self::harness::ReferenceHarness;
pub use self::harness::ReferenceRun;
pub use self::harness::ResourceBudget;
pub use self::harness::TraceEvidence;
pub use self::runner::run_reference_harness;
use super::RuntimeScopeCleanup;
use super::RuntimeState;

type AdmissionRequest = crate::AdmissionRequest;
type Assertion = crate::RuntimeAssertion;
type CapabilityContext = crate::CapabilityContext;
type Event = crate::RuntimeEvent;
type IoValue = preserves::IOValue;
type Message = crate::RuntimeMessage;
type MoltenError = molten_node_host::error::Failure;
type Observer = crate::RuntimeObserver;
type OrderedSet<Value> = std::collections::BTreeSet<Value>;
type Result<T> = molten_node_host::error::Result<T>;
type RuntimePattern = crate::RuntimePattern;
type Step = crate::RuntimeStep;
type Value = crate::RuntimeValue;

const RETRACTION_WITHOUT_ASSERTION: &str = molten_dataspace_core::dataspace::RETRACTION_WITHOUT_ASSERTION;
