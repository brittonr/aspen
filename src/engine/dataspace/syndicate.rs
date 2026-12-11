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

type AdmissionRequest = crate::engine::AdmissionRequest;
type Assertion = crate::engine::RuntimeAssertion;
type CapabilityContext = crate::engine::CapabilityContext;
type Event = crate::engine::RuntimeEvent;
type IoValue = preserves::IOValue;
type Message = crate::engine::RuntimeMessage;
type MoltenError = crate::failures::Failure;
type Observer = crate::engine::RuntimeObserver;
type OrderedSet<Value> = std::collections::BTreeSet<Value>;
type Result<T> = crate::failures::Result<T>;
type RuntimePattern = crate::engine::RuntimePattern;
type Step = crate::engine::RuntimeStep;
type Value = crate::engine::RuntimeValue;

const RETRACTION_WITHOUT_ASSERTION: &str = molten_dataspace_core::dataspace::RETRACTION_WITHOUT_ASSERTION;
