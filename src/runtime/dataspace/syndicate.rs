// The Syndicate reference harness: a `std` shell over the `syndicate` crate that replays runtime
// steps against the kernel dataspace and records parity, trace and flow-control receipts.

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

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime/dataspace/parts/syndicate/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime/dataspace/parts/syndicate/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime/dataspace/parts/syndicate/p002/body.rs"));
