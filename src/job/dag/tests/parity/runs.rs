//! Local runs of the v1, sum and selected graphs in one workspace (first runs and memo-hit reruns),
//! the stage memo keys of their first stages, and the job tool ref those keys bind.

use super::*;

pub(super) const RUN_ROWS: &[&str] = &["run."];
pub(super) const KEY_ROWS: &[&str] = &["memo_key.", "job_tool_"];

fn run_rows(label: &str, run: &JobRun) -> [(String, String); 5] {
    [
        row(&format!("run.{label}.request_ref"), run.request_ref.as_str()),
        row(&format!("run.{label}.stage_receipt_refs"), listing(&run.stage_receipt_refs)),
        row(&format!("run.{label}.output_refs"), listing(&run.output_refs)),
        row(&format!("run.{label}.receipt"), hashed(&run.receipt_value)),
        row(&format!("run.{label}.output"), hashed(&run.output_value)),
    ]
}

#[test]
fn local_run_and_memo_hit_refs_match_base_capture() {
    let workspace = crate::test_support::ProcessWorkspace::new("parity").expect("workspace");
    let (registry, storage) = (workspace.join("registry"), workspace.join("storage"));
    let (cache, chunks) = (workspace.join("cache"), workspace.join("chunks"));
    let options = JobRunOptions {
        registry_root: &registry,
        storage_root: &storage,
        cache_root: &cache,
        chunk_root: &chunks,
        ledger_root: None,
        output_request: None,
    };
    let runs = [
        ("v1.first", v1_dag()),
        ("v1.memo", v1_dag()),
        ("sum.first", sum_dag()),
        ("selected.first", selected_dag()),
        ("selected.memo", selected_dag()),
    ]
    .into_iter()
    .map(|(label, dag)| (label, run_job_dag(&dag, &options).expect("parity run")))
    .collect::<Vec<_>>();
    pin_group(RUN_ROWS, runs.iter().flat_map(|(label, run)| run_rows(label, run)));
}

struct KeyTarget<'a> {
    label: &'a str,
    node: &'a str,
}

fn key_rows(target: KeyTarget<'_>, dag: &JobDag, inputs: &[IoValue]) -> [(String, String); 4] {
    let request = default_output_request(dag).expect("default request");
    let node = dag.nodes.iter().find(|candidate| candidate.id == target.node).expect("keyed node");
    let key = stage_cache_key_input(dag, &request, node, inputs).expect("stage key input");
    let parsed = crate::memo::parse_key(&crate::memo::key_value(&key).expect("key value")).expect("key");
    let label = target.label;
    [
        row(&format!("memo_key.{label}.input_ref"), key.input_ref.as_str()),
        row(&format!("memo_key.{label}.dependency_closure_hash"), key.dependency_closure_hash.as_str()),
        row(&format!("memo_key.{label}.tool_ref"), key.tool_ref.as_str()),
        row(&format!("memo_key.{label}.key_ref"), parsed.key_ref),
    ]
}

#[test]
fn stage_memo_keys_and_tool_ref_match_base_capture() {
    let (v1, selected) = (v1_dag(), selected_dag());
    let source_out = [1_u64, 2, 3].map(crate::codec::u64_value);
    let keys = [
        key_rows(
            KeyTarget {
                label: "v1.source",
                node: "source",
            },
            &v1,
            &[],
        ),
        key_rows(
            KeyTarget {
                label: "v1.map",
                node: "map",
            },
            &v1,
            &source_out,
        ),
        key_rows(
            KeyTarget {
                label: "selected.source",
                node: "source",
            },
            &selected,
            &[],
        ),
        key_rows(
            KeyTarget {
                label: "selected.ident",
                node: "ident",
            },
            &selected,
            &source_out,
        ),
    ];
    let tool = [
        row("job_tool_ref", job_tool_ref().expect("tool ref")),
        row("job_tool_version", JOB_TOOL_VERSION),
    ];
    pin_group(KEY_ROWS, keys.into_iter().flatten().chain(tool));
}
