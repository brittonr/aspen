//! Planning, profiling, and fusion previews over a parsed graph: deterministic local proposals
//! with their canonical records and analysis receipts. Nothing here executes a stage.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod attest;
mod merging;
mod sizing;
mod staging;

pub use attest::*;
pub use merging::*;
pub use sizing::*;
pub use staging::*;

use crate::codec::*;
use crate::denial::*;
use crate::graph::*;
use crate::intake::*;
use crate::limits::*;
use crate::ordering::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowPlan<V = PackedValue> {
    pub plan_ref: String,
    pub job_ref: String,
    pub request_ref: String,
    pub stage_order: Vec<String>,
    pub value: V,
    pub receipt_value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowProfile<V = PackedValue> {
    pub profile_ref: String,
    pub job_ref: String,
    pub request_ref: String,
    pub stage_count: u64,
    pub edge_count: u64,
    pub materialization_boundaries: u64,
    pub value: V,
    pub receipt_value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowFusionPreview<V = PackedValue> {
    pub fusion_ref: String,
    pub job_ref: String,
    pub request_ref: String,
    pub chains: Vec<Vec<String>>,
    pub value: V,
    pub receipt_value: V,
}

revalue!(WorkflowPlan { plan_ref, job_ref, request_ref, stage_order } values { value, receipt_value });
revalue!(WorkflowProfile {
    profile_ref, job_ref, request_ref, stage_count, edge_count, materialization_boundaries
} values { value, receipt_value });
revalue!(WorkflowFusionPreview { fusion_ref, job_ref, request_ref, chains } values { value, receipt_value });

/// The graph and the admitted output request an analysis runs over.
#[derive(Debug)]
pub struct AnalysisInput<'a, V, R> {
    pub dag: &'a WorkflowTopology<V>,
    pub request: &'a OutputRequest<R>,
}

impl<V, R> Clone for AnalysisInput<'_, V, R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V, R> Copy for AnalysisInput<'_, V, R> {}
