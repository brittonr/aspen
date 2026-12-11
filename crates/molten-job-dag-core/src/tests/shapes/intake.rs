//! Output, sync, admission, and execution requests, content refs, and blob-ref submissions.

use molten_preserves_core::build::*;

use super::support::*;
use crate::intake::*;

fn output_input<'a>(dag_ref: &'a str, roots: &'a [String]) -> OutputRequestValueInput<'a> {
    OutputRequestValueInput {
        dag_ref,
        roots,
        materialization: "inline",
        policy_refs: &[],
        handler_profile_ref: None,
        seed_config_ref: None,
    }
}

#[test]
fn output_requests_bind_their_graph_and_roots() {
    let dag = parse(&chain_value()).expect("chain");
    let default = default_output_request(&dag).expect("default");
    assert_eq!(default.roots, ["out"]);
    assert_eq!(default.policy_refs, dag.policy_refs);
    assert_eq!(requested_roots(&dag, &default).expect("roots"), ["out"]);
    let value = job_output_request_value(output_input(&dag.job_ref, &["map".into()])).expect("request");
    let other = test_ref("other-dag");
    let refused = parse_job_output_request_value(&value, &other).expect_err("wrong dag");
    assert!(refused.to_string().starts_with("job output request dag ref"));
    assert!(validate_root_nodes(&dag, &["ghost".into()]).is_err());
    let bad = OutputRequestValueInput {
        materialization: "teleport",
        ..output_input(&dag.job_ref, &[])
    };
    assert_eq!(
        job_output_request_value(bad).expect_err("refused").to_string(),
        "unsupported job output materialization teleport"
    );
}

#[test]
fn sync_admission_and_execution_requests_round_trip() {
    let job = test_ref("job");
    let stages = ["a".to_string()];
    let policy = [test_ref("policy")];
    let sync = job_sync_request_value(SyncRequestValueInput {
        job_ref: &job,
        stage_ids: &stages,
        target_peer: "peer",
        policy_refs: &policy,
        capability_refs: &[],
        evidence_refs: &[],
    })
    .expect("sync");
    let parsed = parse_job_sync_request_value(&sync).expect("parsed");
    assert_eq!(parsed.request_ref, canonical_hash(&sync));
    assert_eq!(parsed.stage_ids, stages);
    let admission = AdmissionRequestValueInput {
        job_ref: &job,
        sync_ref: &parsed.request_ref,
        stage_ids: &stages,
        target_peer: "",
        policy_refs: &policy,
        capability_refs: &[],
        evidence_refs: &[],
        resource_refs: &[],
    };
    assert_eq!(
        job_admission_request_value(admission).expect_err("peer").to_string(),
        "job admission target peer cannot be empty"
    );
    let admitted = job_admission_request_value(AdmissionRequestValueInput {
        target_peer: "peer",
        ..admission
    })
    .expect("ok");
    assert_eq!(parse_job_admission_request_value(&admitted).expect("parsed").sync_ref, parsed.request_ref);
    assert!(parse_job_execution_request_value(&admitted).is_err(), "wrong record kind");
}

fn content(label: &str) -> JobContentRef {
    JobContentRef {
        content_ref: test_ref(label),
        size: 5,
        format: "bytes".into(),
        schema_ref: None,
    }
}

fn submission(executable: JobContentRef) -> BlobRefJobSubmissionValueInput<'static> {
    BlobRefJobSubmissionValueInput {
        job_id: "job",
        operation_id: "blake3:0000000000000000000000000000000000000000000000000000000000000000",
        executable,
        inputs: vec![content("input")],
        output_mode: "chunk-manifest",
        input_schema_refs: &[],
        output_schema_refs: &[],
        effect_manifest_refs: &[],
        handler_profile: "local-echo-v1",
        context_ref: "blake3:1111111111111111111111111111111111111111111111111111111111111111",
        policy_refs: &[],
        provenance_refs: &[],
        evidence_refs: &[],
    }
}

#[test]
fn submissions_carry_content_refs_and_refuse_inline_payloads() {
    let value = job_ref_submission_value(submission(content("exe"))).expect("submission");
    let parsed = parse_job_ref_submission_value(&value).expect("parsed");
    assert_eq!(parsed.submission_ref, canonical_hash(&value));
    assert_eq!(parsed.inputs, [content("input")]);
    let malformed = JobContentRef {
        content_ref: "not-a-ref".into(),
        ..content("exe")
    };
    assert!(job_ref_submission_value(submission(malformed)).is_err());
    let inline = record("inline-bytes", vec![string("payload")]);
    let Packed::Record(fields) = &value else {
        panic!("record")
    };
    let mut tampered = fields.clone();
    tampered.fields[1] = record("job-id", vec![inline]);
    let refused = parse_job_ref_submission_value(&Packed::Record(tampered)).expect_err("inline");
    assert_eq!(refused.to_string(), "job ref submission must use content refs, found inline token inline-bytes");
    let roundtrip =
        parse_job_content_ref_value(&job_content_ref_value(&content("exe")).expect("value")).expect("parse");
    assert_eq!(roundtrip, content("exe"));
}
