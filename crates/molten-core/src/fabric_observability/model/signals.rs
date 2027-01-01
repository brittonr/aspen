//! Metric descriptors, samples, series and events.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum MetricKind {
    Counter,
    Gauge,
}

impl MetricKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Counter => "counter",
            Self::Gauge => "gauge",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum MetricAggregation {
    Sum,
    Last,
    Minimum,
    Maximum,
}

impl MetricAggregation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sum => "sum",
            Self::Last => "last",
            Self::Minimum => "minimum",
            Self::Maximum => "maximum",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricDescriptor {
    pub schema: String,
    pub descriptor_id: String,
    pub descriptor_ref: String,
    pub profile_ref: String,
    pub name: String,
    pub unit: String,
    pub kind: MetricKind,
    pub aggregation: MetricAggregation,
    pub allowed_label_names: Vec<String>,
    pub description: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum LabelClass {
    Public,
    Credential,
    Secret,
    PrivatePath,
    RawTicket,
    Payload,
    UnboundedIdentifier,
    Redacted,
}

impl LabelClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Credential => "credential",
            Self::Secret => "secret",
            Self::PrivatePath => "private-path",
            Self::RawTicket => "raw-ticket",
            Self::Payload => "payload",
            Self::UnboundedIdentifier => "unbounded-identifier",
            Self::Redacted => "redacted",
        }
    }

    pub const fn requires_redaction(self) -> bool {
        !matches!(self, Self::Public | Self::Redacted)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MetricLabel {
    pub name: String,
    pub value: String,
    pub class: LabelClass,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetricSample {
    pub schema: String,
    pub sample_ref: String,
    pub descriptor_ref: String,
    pub context: ObservationContext,
    pub labels: Vec<MetricLabel>,
    pub value: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SeriesIdentity {
    pub descriptor_ref: String,
    pub labels: Vec<MetricLabel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AggregatedSeries {
    pub identity: SeriesIdentity,
    pub descriptor_id: String,
    pub metric_name: String,
    pub unit: String,
    pub kind: MetricKind,
    pub aggregation: MetricAggregation,
    pub value: i64,
    pub source_sample_refs: Vec<String>,
    pub latest_observed_tick: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum EventSeverity {
    Info,
    Warning,
    Error,
}

impl EventSeverity {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warning => "warning",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObservationEvent {
    pub schema: String,
    pub event_ref: String,
    pub event_kind: String,
    pub severity: EventSeverity,
    pub context: ObservationContext,
    pub detail: String,
    pub attributes: Vec<MetricLabel>,
}
