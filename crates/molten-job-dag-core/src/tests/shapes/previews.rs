//! Plans, profiles, and fusion previews.

use super::support::*;
use crate::estimates::*;

#[test]
fn analyses_are_deterministic_and_conservative() {
    let dag = parse(&chain_value()).expect("chain");
    let request = crate::intake::default_output_request(&dag).expect("request");
    let input = AnalysisInput {
        dag: &dag,
        request: &request,
    };
    let plan = plan_workflow(input, &ORACLE).expect("plan");
    assert_eq!(plan.stage_order, ["source", "map", "filter", "out"]);
    assert_eq!(plan_workflow(input, &ORACLE).expect("again"), plan);
    assert_eq!(plan.plan_ref, molten_preserves_core::build::canonical_hash(&plan.value));
    let profile = profile_workflow(input, 0, &ORACLE).expect("profile");
    assert_eq!((profile.stage_count, profile.edge_count, profile.materialization_boundaries), (4, 3, 1));
    let warm = profile_workflow(input, 2, &ORACLE).expect("warm");
    assert_ne!(warm.profile_ref, profile.profile_ref, "cache projection is part of the profile");
    let fusion = fusion_preview_workflow(input, &ORACLE).expect("fusion");
    assert_eq!(fusion.chains, [vec!["map".to_string(), "filter".to_string()]]);
}

#[test]
fn analysis_receipts_refuse_malformed_refs() {
    let receipt = AnalysisReceiptValueInput {
        label: "job-plan-receipt-v1",
        schema: molten_preserves_core::schema::JOB_PLAN_RECEIPT_SCHEMA,
        operation: "plan",
        job_ref: "not-a-ref",
        request_ref: "not-a-ref",
        artifact_ref: "not-a-ref",
        diagnostics: &[],
        checks: &[],
    };
    let refused = analysis_receipt_value(receipt).expect_err("refused");
    assert!(
        refused
            .to_string()
            .starts_with("job analysis receipt job ref must be a canonical blake3 content ref")
    );
}
