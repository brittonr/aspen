//! The fixed inputs of the base capture, rebuilt with kernel builders only.

use super::*;

/// `canonical_hash(string(label))`: the capture's `r(label)`.
pub(super) fn r(label: &str) -> String {
    canonical_hash(&string(label))
}

/// The base test helper `test_ref(label)`: `canonical_hash(<job-dag-test-ref label>)`.
pub(super) fn test_ref(label: &str) -> String {
    canonical_hash(&record("job-dag-test-ref", vec![string(label)]))
}

pub(super) fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

pub(super) fn u64s(items: &[u64]) -> Packed {
    sequence(items.iter().copied().map(u64_value).collect())
}

pub(super) fn op(name: &str) -> Packed {
    record("op", vec![string(name)])
}

pub(super) struct OpArgSpec<'a> {
    pub(super) name: &'a str,
    pub(super) argument: &'a str,
}

pub(super) struct EdgeEndpoints<'a> {
    pub(super) from_node: &'a str,
    pub(super) to_node: &'a str,
}

struct PlainNodeSpec<'a> {
    id: &'a str,
    kind: &'a str,
}

pub(super) fn op_arg(spec: OpArgSpec<'_>) -> Packed {
    record("op", vec![string(spec.name), string(spec.argument)])
}

fn plain_node(spec: PlainNodeSpec<'_>, input_ports: &[String], config: Packed) -> Packed {
    stage_node_value(
        NodeValueInput {
            id: spec.id,
            kind: spec.kind,
            stage_artifact_ref: None,
            input_ports,
            output_ports: &ids(&["out"]),
            config,
            effect_manifest_refs: &[],
            policy_refs: &[],
            evidence_refs: &[],
        },
        &CanonicalOrder,
    )
    .expect("node value")
}

pub(super) fn stream(edge: EdgeEndpoints<'_>) -> Packed {
    stage_edge_value(EdgeValueInput {
        from_node: edge.from_node,
        from_port: "out",
        to_node: edge.to_node,
        to_port: "in",
        schema_ref: None,
        partitioning: "single",
        materialization: "stream",
    })
    .expect("stream edge value")
}

pub(super) struct Nodes {
    pub(super) source: Packed,
    pub(super) map: Packed,
    pub(super) filter: Packed,
    pub(super) reduce: Packed,
    pub(super) materialize: Packed,
}

pub(super) fn nodes() -> Nodes {
    let input = ids(&["in"]);
    let node = |id, kind, ports: &[String], cfg| plain_node(PlainNodeSpec { id, kind }, ports, cfg);
    let oa = |name, argument| op_arg(OpArgSpec { name, argument });
    Nodes {
        source: node("source", "source", &[], record("source", vec![record("values", vec![u64s(&[1, 2, 3])])])),
        map: node("map", "map", &input, oa("wrap", "tagged")),
        filter: node("filter", "filter", &input, oa("match-record", "wrapped")),
        reduce: node("sum", "reduce", &input, op("sum-u64")),
        materialize: node("out", "materialize", &input, record("materialize", vec![string("inline")])),
    }
}

/// `source -> map(wrap tagged) -> filter(match-record wrapped) -> out(materialize inline)` with
/// graph-level schema, policy and evidence refs.
pub(super) fn workflow_v1_value(nodes: &Nodes) -> Packed {
    workflow_value(WorkflowValueInput {
        nodes: vec![
            nodes.source.clone(),
            nodes.map.clone(),
            nodes.filter.clone(),
            nodes.materialize.clone(),
        ],
        edges: [("source", "map"), ("map", "filter"), ("filter", "out")]
            .into_iter()
            .map(|(from_node, to_node)| stream(EdgeEndpoints { from_node, to_node }))
            .collect(),
        output_roots: &ids(&["out"]),
        schema_refs: &[r("parity-dag-schema")],
        effect_manifest_refs: &[],
        policy_refs: &[r("parity-dag-policy")],
        evidence_refs: &[r("parity-dag-evidence")],
    })
    .expect("v1 dag value")
}

/// `source -> sum(reduce sum-u64) -> out(materialize inline)`, no refs.
pub(super) fn workflow_sum_value(nodes: &Nodes) -> Packed {
    workflow_value(WorkflowValueInput {
        nodes: vec![nodes.source.clone(), nodes.reduce.clone(), nodes.materialize.clone()],
        edges: vec![
            stream(EdgeEndpoints {
                from_node: "source",
                to_node: "sum",
            }),
            stream(EdgeEndpoints {
                from_node: "sum",
                to_node: "out",
            }),
        ],
        output_roots: &ids(&["out"]),
        schema_refs: &[],
        effect_manifest_refs: &[],
        policy_refs: &[],
        evidence_refs: &[],
    })
    .expect("sum dag value")
}

pub(super) fn parsed(value: &Packed) -> WorkflowTopology {
    parse_workflow_value(value, &KahnOracle, &LegacyOnly, &CanonicalOrder).expect("parse job dag")
}

/// The capture's sync, admission and execution request chain over the v1 graph.
pub(super) struct Flow {
    pub(super) dag: WorkflowTopology,
    pub(super) sync_value: Packed,
    pub(super) admission_request: AdmissionRequest,
    pub(super) admission: AdmissionReceipt,
    pub(super) execution_value: Packed,
    pub(super) execution: ExecutionRequest,
    pub(super) stage_order: Vec<String>,
}

fn admission_request(job_ref: &str) -> AdmissionRequest {
    let value = admission_request_value(AdmissionRequestValueInput {
        job_ref,
        sync_ref: &r("parity-sync-receipt"),
        stage_ids: &[],
        target_peer: "peer:parity",
        policy_refs: &[r("parity-admission-policy")],
        capability_refs: &[r("parity-admission-capability")],
        evidence_refs: &[r("parity-sync-receipt"), r("parity-source-gate")],
        resource_refs: &[r("parity-resource-a"), r("parity-resource-b")],
    })
    .expect("admission request value");
    parse_admission_request_value(&value).expect("admission request")
}

fn admission_receipt(request: &AdmissionRequest, stage_order: &[String]) -> AdmissionReceipt {
    let value = admission_receipt_value(AdmissionReceiptValueInput {
        operation: "admit-loopback",
        decision: "pass",
        request,
        plan_ref: &r("parity-admission-plan"),
        closure_refs: &[r("parity-closure-a"), r("parity-closure-b")],
        stage_order,
        authority_receipt_refs: &[r("parity-authority-receipt")],
        source_gate_validation_refs: &[r("parity-source-gate-validation")],
        resource_verdict: "pass",
        diagnostics: &[],
        checks: &[("loopback-admission", "pass"), ("no-execution", "pass")],
    })
    .expect("admission receipt value");
    parse_admission_receipt_value(&value).expect("admission receipt")
}

pub(super) fn flow() -> Flow {
    let dag = parsed(&workflow_v1_value(&nodes()));
    let sync_value = sync_request_value(SyncRequestValueInput {
        job_ref: &dag.job_ref,
        stage_ids: &ids(&["source", "map"]),
        target_peer: "peer:parity",
        policy_refs: &[r("parity-sync-policy")],
        capability_refs: &[r("parity-sync-capability")],
        evidence_refs: &[r("parity-sync-evidence")],
    })
    .expect("sync request value");
    let admission_request = admission_request(&dag.job_ref);
    let stage_order = ids(&["source", "map", "filter", "out"]);
    let admission = admission_receipt(&admission_request, &stage_order);
    let execution_value = execution_request_value(ExecutionRequestValueInput {
        job_ref: &dag.job_ref,
        admission_ref: &admission.receipt_ref,
        stage_ids: &stage_order,
        target_peer: "peer:parity",
        storage_profile_ref: &r("parity-storage-profile"),
        cache_profile_ref: &r("parity-cache-profile"),
        chunk_profile_ref: &r("parity-chunk-profile"),
        policy_refs: &[r("parity-admission-policy")],
        capability_refs: &[r("parity-admission-capability")],
        resource_refs: &[r("parity-resource-a"), r("parity-resource-b")],
    })
    .expect("execution request value");
    let execution = parse_execution_request_value(&execution_value).expect("execution request");
    assert_eq!(execution.job_ref, dag.job_ref);
    assert_eq!(execution.admission_ref, admission.receipt_ref);
    Flow {
        dag,
        sync_value,
        admission_request,
        admission,
        execution_value,
        execution,
        stage_order,
    }
}

pub(super) fn executable() -> ArtifactContentRef {
    ArtifactContentRef {
        content_ref: r("parity-executable"),
        size_bytes: 4,
        format: "elf-executable".to_string(),
        schema_ref: None,
    }
}

pub(super) fn input_content() -> ArtifactContentRef {
    ArtifactContentRef {
        content_ref: r("parity-input"),
        size_bytes: 5,
        format: "bytes".to_string(),
        schema_ref: Some(r("parity-input-schema")),
    }
}

/// The capture's blob-ref job submission value and its parse.
pub(super) fn submission() -> (Packed, BlobRefSubmission) {
    let value = blob_ref_submission_value(BlobRefSubmissionValueInput {
        job_id: "parity-job",
        operation_id: &r("parity-operation"),
        executable: executable(),
        inputs: vec![input_content()],
        output_mode: "chunk-manifest",
        input_schema_refs: &[r("parity-input-schema")],
        output_schema_refs: &[r("parity-output-schema")],
        effect_manifest_refs: &[r("parity-effect")],
        handler_profile: "local-echo-v1",
        context_ref: &r("parity-authority"),
        policy_refs: &[r("parity-policy")],
        provenance_refs: &[r("parity-provenance")],
        evidence_refs: &[r("parity-evidence")],
    })
    .expect("submission value");
    let parsed = parse_blob_ref_submission_value(&value).expect("submission");
    assert_eq!(parsed.job_id, "parity-job");
    assert_eq!(parsed.inputs.len(), 1);
    (value, parsed)
}
