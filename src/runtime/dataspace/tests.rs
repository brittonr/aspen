// The shell tests name the kernel's runtime types by the short names the extracted state shards
// used to declare in this module's scope.
type ActorId = crate::runtime::ActorId;
type CapabilityContext = crate::runtime::CapabilityContext;
type Envelope = crate::runtime::Envelope;
type Event = crate::runtime::RuntimeEvent;
type Message = crate::runtime::RuntimeMessage;
type PredicateDecision = crate::runtime::PredicateDecision;
type RuntimePattern = crate::runtime::RuntimePattern;
type Step = crate::runtime::RuntimeStep;
type Value = crate::runtime::RuntimeValue;

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/runtime/dataspace/parts/tests/p000/body.rs"));
