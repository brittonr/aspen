//! The single mapping table from local service-state vocabularies to the shared assertion set. The
//! lifecycle state machine, the system-extension phase vocabulary, and the production readiness
//! report each contribute one row per local value.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
const FLAG_STARTED: u8 = 1 << 0;
const FLAG_READY: u8 = 1 << 1;
const FLAG_FAILED: u8 = 1 << 2;
const FLAG_NORMAL_FINISH: u8 = 1 << 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ServiceStateVocabulary {
    Lifecycle,
    Extension,
    Readiness,
}

impl ServiceStateVocabulary {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lifecycle => "lifecycle",
            Self::Extension => "extension",
            Self::Readiness => "readiness",
        }
    }
}

/// One row of the single mapping table from a local vocabulary value to the shared assertion set.
/// A normal-finish row reports `complete` only when the one-shot finished normally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceStateMappingRow {
    pub vocabulary: ServiceStateVocabulary,
    pub local_value: &'static str,
    flags: u8,
}

impl ServiceStateMappingRow {
    pub const fn is_started(&self) -> bool {
        self.flags & FLAG_STARTED != 0
    }

    pub const fn is_ready(&self) -> bool {
        self.flags & FLAG_READY != 0
    }

    pub const fn is_failed(&self) -> bool {
        self.flags & FLAG_FAILED != 0
    }

    pub const fn is_normal_finish(&self) -> bool {
        self.flags & FLAG_NORMAL_FINISH != 0
    }
}

const fn row(vocabulary: ServiceStateVocabulary, local_value: &'static str, flags: u8) -> ServiceStateMappingRow {
    ServiceStateMappingRow {
        vocabulary,
        local_value,
        flags,
    }
}

const fn lifecycle(local_value: &'static str, flags: u8) -> ServiceStateMappingRow {
    row(ServiceStateVocabulary::Lifecycle, local_value, flags)
}

const fn extension(local_value: &'static str, flags: u8) -> ServiceStateMappingRow {
    row(ServiceStateVocabulary::Extension, local_value, flags)
}

const fn readiness(local_value: &'static str, flags: u8) -> ServiceStateMappingRow {
    row(ServiceStateVocabulary::Readiness, local_value, flags)
}

const SERVICE_STATE_MAPPING: &[ServiceStateMappingRow] = &[
    // Lifecycle state machine.
    lifecycle("declared", 0),
    lifecycle("spawning", 0),
    lifecycle("starting", FLAG_STARTED),
    lifecycle("ready", FLAG_STARTED | FLAG_READY),
    lifecycle("degraded", FLAG_STARTED),
    lifecycle("stopping", FLAG_STARTED),
    lifecycle("stopped", FLAG_STARTED | FLAG_NORMAL_FINISH),
    lifecycle("failed", FLAG_FAILED),
    lifecycle("restarting", FLAG_STARTED),
    lifecycle("cleaned", 0),
    // System extension phase.
    extension("absent", 0),
    extension("installed", 0),
    extension("admitted", 0),
    extension("initializing", 0),
    extension("initialized", 0),
    extension("starting", FLAG_STARTED),
    extension("running", FLAG_STARTED | FLAG_READY),
    extension("checkpointing", FLAG_STARTED | FLAG_READY),
    extension("recovering", FLAG_STARTED),
    extension("restarting", FLAG_STARTED),
    extension("upgrading", FLAG_STARTED),
    extension("rolling-back", FLAG_STARTED),
    extension("draining", FLAG_STARTED),
    extension("drained", FLAG_STARTED),
    extension("shutting-down", FLAG_STARTED),
    extension("failed", FLAG_FAILED),
    extension("quarantined", FLAG_FAILED),
    extension("stopped", FLAG_STARTED | FLAG_NORMAL_FINISH),
    extension("removed", 0),
    // Production readiness report.
    readiness("ready", FLAG_STARTED | FLAG_READY),
    readiness("failed", FLAG_FAILED),
];

/// The single mapping table from local vocabulary values to the shared set.
pub fn service_state_mapping() -> &'static [ServiceStateMappingRow] {
    SERVICE_STATE_MAPPING
}

pub(crate) fn mapping_row(
    vocabulary: ServiceStateVocabulary,
    local_value: &str,
) -> Option<&'static ServiceStateMappingRow> {
    SERVICE_STATE_MAPPING
        .iter()
        .find(|row| row.vocabulary == vocabulary && row.local_value == local_value)
}
