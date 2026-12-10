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

type AdmissionRequest = crate::runtime::AdmissionRequest;
type Assertion = crate::runtime::RuntimeAssertion;
type CapabilityContext = crate::runtime::CapabilityContext;
type Event = crate::runtime::RuntimeEvent;
type IoValue = preserves::IOValue;
type Message = crate::runtime::RuntimeMessage;
type MoltenError = crate::error::Failure;
type Observer = crate::runtime::RuntimeObserver;
type OrderedSet<Value> = std::collections::BTreeSet<Value>;
type Result<T> = crate::error::Result<T>;
type RuntimePattern = crate::runtime::RuntimePattern;
type Step = crate::runtime::RuntimeStep;
type Value = crate::runtime::RuntimeValue;

const RETRACTION_WITHOUT_ASSERTION: &str = molten_dataspace_core::dataspace::RETRACTION_WITHOUT_ASSERTION;
