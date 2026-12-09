//! Pure system-extension manifest, lifecycle, dispatch, and supervision laws.
//!
//! This module contains no code loading, filesystem, network, clock, process,
//! environment, or persistence effects. The outer `molten` crate owns callback
//! invocation and canonical Preserves evidence.

// Module files live in per-topic directories; each module name avoids the words of the items it
// defines.
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
#[path = "supervision/budget.rs"]
mod budget;
#[path = "manifest/checks.rs"]
mod checks;
#[path = "recovery/cohort.rs"]
mod cohort;
#[path = "generation/mod.rs"]
mod epoch;
#[path = "manifest/intake.rs"]
mod intake;
#[path = "supervision/ledger.rs"]
mod ledger;
mod native_host;
#[path = "recovery/planner.rs"]
mod planner;
#[path = "callback/ports.rs"]
mod ports;
#[path = "supervision/probe.rs"]
mod probe;
#[path = "recovery/redelivery.rs"]
mod redelivery;
#[path = "callback/results.rs"]
mod results;
#[path = "callback/routing.rs"]
mod routing;
#[path = "lifecycle/stages.rs"]
mod stages;
#[path = "lifecycle/stepper.rs"]
mod stepper;
#[path = "manifest/upgrade.rs"]
mod upgrade;
#[path = "facade/mod.rs"]
mod veneer;
#[path = "supervision/verdicts.rs"]
mod verdicts;

#[cfg(test)]
mod hostingtests;
#[cfg(test)]
mod incarnationtests;
#[cfg(test)]
mod recoverytests;
#[cfg(test)]
mod tests;

pub use budget::*;
pub use cohort::*;
pub use epoch::Generation;
pub use epoch::Incarnation;
pub use intake::*;
pub use ledger::*;
pub use native_host::*;
pub use planner::*;
pub use ports::*;
pub use probe::*;
pub use redelivery::*;
pub use results::*;
pub use routing::*;
pub use stages::*;
pub use stepper::*;
pub use upgrade::*;
pub use veneer::*;
pub use verdicts::*;

pub const SYSTEM_EXTENSION_MANIFEST_SCHEMA: &str = "molten.system-extension.manifest.v1";
pub const SYSTEM_EXTENSION_LIFECYCLE_SCHEMA: &str = "molten.system-extension.lifecycle.v2";
pub const SYSTEM_EXTENSION_CALLBACK_SCHEMA: &str = "molten.system-extension.callback.v1";
pub const SYSTEM_EXTENSION_EXECUTION_BINDING_SCHEMA: &str = "molten.system-extension.execution-binding.v1";
pub const SYSTEM_EXTENSION_TYPED_EFFECT_SCHEMA: &str = "molten.system-extension.typed-effect.v1";
pub const SYSTEM_EXTENSION_EFFECT_COMPLETION_SCHEMA: &str = "molten.system-extension.effect-completion.v2";
pub const SYSTEM_EXTENSION_STATE_MIGRATION_SCHEMA: &str = "molten.system-extension.state-migration.v1";
pub const SYSTEM_EXTENSION_READINESS_SCHEMA: &str = "molten.system-extension.readiness.v1";
pub const SYSTEM_EXTENSION_STATUS_SCHEMA: &str = "molten.system-extension.status.v1";

pub(crate) const MAX_SYSTEM_EXTENSION_ITEMS: usize = 128;
pub(crate) const INITIAL_SYSTEM_EXTENSION_GENERATION: Generation = Generation::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CallbackKind {
    Initialize,
    Start,
    Request,
    Message,
    StreamOpen,
    StreamEvent,
    Timer,
    Health,
    Checkpoint,
    Recover,
    Drain,
    Shutdown,
}

impl CallbackKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Initialize => "initialize",
            Self::Start => "start",
            Self::Request => "request",
            Self::Message => "message",
            Self::StreamOpen => "stream-open",
            Self::StreamEvent => "stream-event",
            Self::Timer => "timer",
            Self::Health => "health",
            Self::Checkpoint => "checkpoint",
            Self::Recover => "recover",
            Self::Drain => "drain",
            Self::Shutdown => "shutdown",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "initialize" => Some(Self::Initialize),
            "start" => Some(Self::Start),
            "request" => Some(Self::Request),
            "message" => Some(Self::Message),
            "stream-open" => Some(Self::StreamOpen),
            "stream-event" => Some(Self::StreamEvent),
            "timer" => Some(Self::Timer),
            "health" => Some(Self::Health),
            "checkpoint" => Some(Self::Checkpoint),
            "recover" => Some(Self::Recover),
            "drain" => Some(Self::Drain),
            "shutdown" => Some(Self::Shutdown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ExecutionProfile {
    InProcessNative,
    NativeProcess,
    SandboxedComponent,
}

impl ExecutionProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InProcessNative => "in-process-native",
            Self::NativeProcess => "native-process",
            Self::SandboxedComponent => "sandboxed-component",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SystemExtensionNonClaim {
    InstallationIsNotActivation,
    ArtifactIsNotAuthority,
    CallbackSuccessIsNotConsensus,
    CallbackSuccessIsNotDurability,
    CallbackSuccessIsNotProtocolCompatibility,
    CallbackSuccessIsNotSemanticCorrectness,
}

impl SystemExtensionNonClaim {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InstallationIsNotActivation => "installation-is-not-activation",
            Self::ArtifactIsNotAuthority => "artifact-is-not-authority",
            Self::CallbackSuccessIsNotConsensus => "callback-success-is-not-consensus-proof",
            Self::CallbackSuccessIsNotDurability => "callback-success-is-not-durability-proof",
            Self::CallbackSuccessIsNotProtocolCompatibility => "callback-success-is-not-protocol-compatibility-proof",
            Self::CallbackSuccessIsNotSemanticCorrectness => {
                "callback-success-is-not-extension-semantic-correctness-proof"
            }
        }
    }
}

const REQUIRED_NON_CLAIM_COUNT: usize = 6;

pub const REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS: [SystemExtensionNonClaim; REQUIRED_NON_CLAIM_COUNT] = [
    SystemExtensionNonClaim::InstallationIsNotActivation,
    SystemExtensionNonClaim::ArtifactIsNotAuthority,
    SystemExtensionNonClaim::CallbackSuccessIsNotConsensus,
    SystemExtensionNonClaim::CallbackSuccessIsNotDurability,
    SystemExtensionNonClaim::CallbackSuccessIsNotProtocolCompatibility,
    SystemExtensionNonClaim::CallbackSuccessIsNotSemanticCorrectness,
];

pub(crate) fn valid_token(value: &str) -> bool {
    crate::fabric::valid_fabric_token(value)
}

pub(crate) fn valid_ref(value: &str) -> bool {
    crate::fabric::valid_blake3_ref(value)
}

pub(crate) fn duplicates<T: Ord>(values: &[T]) -> bool {
    crate::fabric::has_duplicates(values)
}
