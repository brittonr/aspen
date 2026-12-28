//! The suite, run and replay types of the worker runtime.

use molten_preserves_core::model::*;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
use crate::roster::*;

/// The startup evidence a suite carries: every ref the runtime binds into a started service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvidenceInput {
    pub authority_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub resource_refs: Vec<String>,
    pub effect_profile_refs: Vec<String>,
    pub source_gate_refs: Vec<String>,
    pub scheduler_ref: Option<String>,
    pub effect_log_refs: Vec<String>,
}

/// The records a suite is built from. `V` is the value type of the records; the kernel builds
/// suites from `PackedValue`s, and the shell keeps its own values in the same shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiteInput<V = PackedValue> {
    pub manifests: Vec<V>,
    pub demands: Vec<V>,
    pub statuses: Vec<V>,
    pub evidence: EvidenceInput,
}

/// A parsed, validated suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suite {
    pub suite_ref: String,
    pub manifests: Vec<ServiceManifest>,
    pub demands: Vec<ServiceDemand>,
    pub statuses: Vec<ServiceStatus>,
    pub evidence: EvidenceInput,
    pub value: PackedValue,
}

/// A suite run, or a parsed run report: the report and every record the run emitted. `V` is the
/// value type of the records; the kernel runs on `PackedValue`s and the shell maps them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run<V = PackedValue> {
    pub suite_ref: String,
    pub suite_value: V,
    pub report_ref: String,
    pub lifecycle_receipts: Vec<V>,
    pub statuses: Vec<V>,
    pub readiness_assertions: Vec<V>,
    pub replay_identities: Vec<V>,
    pub turn_contexts: Vec<V>,
    pub value: V,
}

impl<V> Run<V> {
    /// The same run with every record value mapped by `map`.
    pub fn try_map_values<W, E>(self, mut map: impl FnMut(V) -> Result<W, E>) -> Result<Run<W>, E> {
        Ok(Run {
            suite_ref: self.suite_ref,
            suite_value: map(self.suite_value)?,
            report_ref: self.report_ref,
            lifecycle_receipts: self.lifecycle_receipts.into_iter().map(&mut map).collect::<Result<Vec<_>, _>>()?,
            statuses: self.statuses.into_iter().map(&mut map).collect::<Result<Vec<_>, _>>()?,
            readiness_assertions: self.readiness_assertions.into_iter().map(&mut map).collect::<Result<Vec<_>, _>>()?,
            replay_identities: self.replay_identities.into_iter().map(&mut map).collect::<Result<Vec<_>, _>>()?,
            turn_contexts: self.turn_contexts.into_iter().map(&mut map).collect::<Result<Vec<_>, _>>()?,
            value: map(self.value)?,
        })
    }
}

/// The decision of replaying a run report against its embedded suite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Replay {
    pub expected_report_ref: String,
    pub actual_report_ref: String,
    pub decision: String,
}
