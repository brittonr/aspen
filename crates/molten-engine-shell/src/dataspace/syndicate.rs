// The Syndicate reference harness: a `std` shell over the `syndicate` crate that replays runtime
// steps against the kernel dataspace and records parity, trace and flow-control receipts.

mod assertions;
mod runner;
#[path = "syndicate/harness.rs"]
mod spec;

pub use self::runner::run_reference_harness;
pub use self::spec::FlowControlReceipt;
pub use self::spec::ParityReceipt;
pub use self::spec::ReferenceHarness;
pub use self::spec::ReferenceRun;
pub use self::spec::ResourceBudget;
pub use self::spec::TraceEvidence;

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
