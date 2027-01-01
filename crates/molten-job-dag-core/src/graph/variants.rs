//! The selected-sequence profile (`job-dag-v2`) and the port that admits its stages.
//!
//! The profile's stage registry stays in the `molten` shell: its source text is hashed into every
//! selected stage signature, so moving or rewriting it would change canonical job identities. The
//! kernel recognises the profile, parses the graph like any other, and asks the registry through
//! [`SequenceAdmission`] to admit the stages, ports, connections, and port metadata.

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The version a selected-sequence graph carries.
pub const SEQUENCE_VERSION: &str = "selected-sequence-v2";
/// The schema a selected-sequence graph carries.
pub const SEQUENCE_SCHEMA: &str = "molten.job-dag.selected-sequence.v2";
/// The record label of a selected-sequence graph.
pub const SEQUENCE_LABEL: &str = "job-dag-v2";

/// A parsed selected-sequence graph awaiting profile admission.
#[derive(Debug, Clone, Copy)]
pub struct SequenceAdmissionInput<'a> {
    pub nodes: &'a [StageNode],
    pub edges: &'a [StageEdge],
    pub output_roots: &'a [String],
    /// The graph's `<nodes [...]>` field, for the port metadata check.
    pub nodes_field: &'a PackedValue,
}

/// Admits a selected-sequence graph against the profile registry.
pub trait SequenceAdmission {
    /// Admit the graph's stage implementations, signatures, ports, connections and roots, then its
    /// port metadata; refuse with the registry's own message.
    fn admit(&self, input: SequenceAdmissionInput<'_>) -> Result<()>;
}

/// A registry that admits no selected-sequence graph, for callers that accept only `job-dag-v1`.
#[derive(Debug, Clone, Copy, Default)]
pub struct LegacyOnly;

impl SequenceAdmission for LegacyOnly {
    fn admit(&self, _input: SequenceAdmissionInput<'_>) -> Result<()> {
        Err(WorkflowError::rejected("unsupported selected stage/profile"))
    }
}
