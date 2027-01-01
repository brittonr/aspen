use serde::Deserialize;
use serde::Serialize;

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DispatchOrdering {
    StrictFifo,
    RetryInterleaving,
}

impl DispatchOrdering {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::StrictFifo => "strict-fifo",
            Self::RetryInterleaving => "retry-interleaving",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DispatchBackoff {
    Fixed,
    Exponential,
}

impl DispatchBackoff {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Exponential => "exponential",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum PoisonItemHandling {
    DeadLetter,
    RetainInFlight,
}

impl PoisonItemHandling {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DeadLetter => "dead-letter",
            Self::RetainInFlight => "retain-in-flight",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchRule {
    pub schema: String,
    pub policy_id: String,
    #[serde(rename = "visibility_timeout_ticks")]
    pub visibility_lease_ticks: u64,
    pub maximum_attempts: u64,
    #[serde(rename = "retry_base_delay_ticks")]
    pub retry_base_backoff_ticks: u64,
    #[serde(rename = "retry_maximum_delay_ticks")]
    pub retry_maximum_backoff_ticks: u64,
    pub retry_backoff: DispatchBackoff,
    pub ordering: DispatchOrdering,
    pub dead_letter_queue_id: String,
    pub dead_letter_retention_ticks: u64,
    #[serde(rename = "ready_capacity")]
    pub ready_max_items: u32,
    #[serde(rename = "in_flight_capacity")]
    pub in_flight_max_items: u32,
    #[serde(rename = "retry_capacity")]
    pub retry_max_items: u32,
    #[serde(rename = "dead_letter_capacity")]
    pub dead_letter_max_items: u32,
    #[serde(rename = "metadata_byte_limit")]
    pub metadata_limit_bytes: u32,
    #[serde(rename = "status_item_limit")]
    pub status_max_items: u32,
    pub completion_authority_ref: String,
    pub expiry_authority_ref: String,
    pub redrive_authority_ref: String,
    pub retention_authority_ref: String,
    pub retryable_failure_classes: alloc::collections::BTreeSet<String>,
    pub poison_failure_classes: alloc::collections::BTreeSet<String>,
    pub poison_item_handling: PoisonItemHandling,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchManifest {
    pub schema: String,
    pub extension_id: String,
    pub service_id: String,
    pub service_generation: u64,
    pub implementation_ref: String,
    pub time_profile_ref: String,
    pub policy_ref: String,
    pub port_bindings: alloc::collections::BTreeMap<String, String>,
    pub non_claims: Vec<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum DispatchCurrentness {
    Linearizable,
    EquivalentFenced,
    LocalStale,
    Unknown,
}

impl DispatchCurrentness {
    pub const fn is_current(self) -> bool {
        matches!(self, Self::Linearizable | Self::EquivalentFenced)
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linearizable => "linearizable",
            Self::EquivalentFenced => "equivalent-fenced",
            Self::LocalStale => "local-stale",
            Self::Unknown => "unknown",
        }
    }
}
