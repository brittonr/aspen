//! The canonical job DAG: nodes, edges, and graphs, with their builders and parsers.
//!
//! Record types are generic over the value type `V` of their carried values (stage configs and the
//! canonical record itself), `PackedValue` by default. The `molten` shell instantiates them with
//! its own value type and converts with `map_values`.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod build;
mod decode;
mod variants;

pub use build::*;
pub use decode::*;
pub use variants::*;

mod support {
    pub use crate::codec::guards::validate_node_id;
    pub use crate::codec::guards::validate_stage_operation;
    pub use crate::codec::scan::AmbientTokenOrder;
    pub use crate::codec::writers::local_ref;
}

pub use self::support::*;
use crate::codec::*;
use crate::denial::*;
use crate::limits::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkflowTopology<V = PackedValue> {
    pub job_ref: String,
    pub version: String,
    pub nodes: Vec<StageNode<V>>,
    pub edges: Vec<StageEdge>,
    pub output_roots: Vec<String>,
    pub schema_refs: Vec<String>,
    pub effect_manifest_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageNode<V = PackedValue> {
    pub id: String,
    pub kind: String,
    pub stage_artifact_ref: Option<String>,
    pub input_ports: Vec<String>,
    pub output_ports: Vec<String>,
    pub config: V,
    pub effect_manifest_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub checks: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageEdge {
    pub from_node: String,
    pub from_port: String,
    pub to_node: String,
    pub to_port: String,
    pub schema_ref: Option<String>,
    pub partitioning: String,
    pub materialization: String,
}

#[derive(Debug, Clone)]
pub struct NodeValueInput<'a, V = PackedValue> {
    pub id: &'a str,
    pub kind: &'a str,
    pub stage_artifact_ref: Option<&'a str>,
    pub input_ports: &'a [String],
    pub output_ports: &'a [String],
    pub config: V,
    pub effect_manifest_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct EdgeValueInput<'a> {
    pub from_node: &'a str,
    pub from_port: &'a str,
    pub to_node: &'a str,
    pub to_port: &'a str,
    pub schema_ref: Option<&'a str>,
    pub partitioning: &'a str,
    pub materialization: &'a str,
}

#[derive(Debug, Clone)]
pub struct WorkflowValueInput<'a, V = PackedValue> {
    pub nodes: Vec<V>,
    pub edges: Vec<V>,
    pub output_roots: &'a [String],
    pub schema_refs: &'a [String],
    pub effect_manifest_refs: &'a [String],
    pub policy_refs: &'a [String],
    pub evidence_refs: &'a [String],
}

revalue!(StageNode {
    id, kind, stage_artifact_ref, input_ports, output_ports, effect_manifest_refs, policy_refs, evidence_refs, checks
} values { config });

impl<V> WorkflowTopology<V> {
    /// The same graph carrying every value converted by `convert`.
    pub fn map_values<W, E>(
        self,
        convert: &mut impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<WorkflowTopology<W>, E> {
        let mut nodes = Vec::with_capacity(self.nodes.len());
        for node in self.nodes {
            nodes.push(node.map_values(convert)?);
        }
        Ok(WorkflowTopology {
            job_ref: self.job_ref,
            version: self.version,
            nodes,
            edges: self.edges,
            output_roots: self.output_roots,
            schema_refs: self.schema_refs,
            effect_manifest_refs: self.effect_manifest_refs,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
            value: convert(self.value)?,
        })
    }
}

impl<'a, V> NodeValueInput<'a, V> {
    /// The same input carrying its config converted by `convert`.
    pub fn map_values<W, E>(
        self,
        convert: &mut impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<NodeValueInput<'a, W>, E> {
        Ok(NodeValueInput {
            id: self.id,
            kind: self.kind,
            stage_artifact_ref: self.stage_artifact_ref,
            input_ports: self.input_ports,
            output_ports: self.output_ports,
            config: convert(self.config)?,
            effect_manifest_refs: self.effect_manifest_refs,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
        })
    }
}

impl<'a, V> WorkflowValueInput<'a, V> {
    /// The same input carrying its node and edge values converted by `convert`.
    pub fn map_values<W, E>(
        self,
        convert: &mut impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<WorkflowValueInput<'a, W>, E> {
        let mut nodes = Vec::with_capacity(self.nodes.len());
        for node in self.nodes {
            nodes.push(convert(node)?);
        }
        let mut edges = Vec::with_capacity(self.edges.len());
        for edge in self.edges {
            edges.push(convert(edge)?);
        }
        Ok(WorkflowValueInput {
            nodes,
            edges,
            output_roots: self.output_roots,
            schema_refs: self.schema_refs,
            effect_manifest_refs: self.effect_manifest_refs,
            policy_refs: self.policy_refs,
            evidence_refs: self.evidence_refs,
        })
    }
}
