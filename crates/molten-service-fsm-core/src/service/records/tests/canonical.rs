//! Round trips, variants and explicit-boundary denials of the service records.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::reader::*;
use molten_preserves_core::writer::*;

use super::super::*;
use super::fixtures::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn decode(value: &PackedValue) -> PackedValue {
    decode_canonical(&encode_canonical(value), &DecodeLimits::IN_MEMORY).expect("decode canonical record")
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_manifest_roundtrips_with_stable_ref() {
    let value = service_manifest_value(&manifest_input()).expect("manifest value");
    let parsed = parse_service_manifest(&value).expect("parse manifest");
    let reparsed = parse_service_manifest(&decode(&value)).expect("parse decoded manifest");
    assert_eq!(parsed.service_id, "svc:web");
    assert_eq!(parsed.dependencies, vec!["svc:db".to_string()]);
    assert_eq!(parsed.manifest_ref, canonical_hash(&decode(&value)));
    assert_eq!(parsed, reparsed);
}

/// `<service-manifest-v1 ...>` with the given scalar references and reference sequences.
fn manifest_with_refs(scalar: &str, refs: &[&str]) -> PackedValue {
    let refs: Vec<String> = refs.iter().map(ToString::to_string).collect();
    record("service-manifest-v1", vec![
        string("molten.service.manifest.v1"),
        record("service-id", vec![string("svc:web")]),
        record("owner", vec![string(scalar)]),
        record("target", vec![string(scalar)]),
        record("requires", vec![sequence(Vec::new())]),
        record("provides", vec![sequence(Vec::new())]),
        record("restart-policy", vec![string(scalar)]),
        record("policy", vec![refs_sequence(&refs)]),
        record("resource", vec![refs_sequence(&refs)]),
        record("effect-profile", vec![refs_sequence(&refs)]),
        checks_value(&[
            ("explicit-authority", "pass"),
            ("policy-resource-effect-declared", "pass"),
        ]),
    ])
}

// r[verify molten.sam_service_records_ledger.spec.explicit_boundaries]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_manifest_requires_explicit_boundaries() {
    let mut input = manifest_input();
    input.policy_refs.clear();
    let error = service_manifest_value(&input).expect_err("missing policy denied");
    assert!(error.to_string().contains("service policy refs"));

    assert!(parse_service_manifest(&manifest_with_refs("not-a-ref", &[])).is_err());

    let short_ref = manifest_with_refs("blake3:short", &["blake3:short"]);
    let error = parse_service_manifest(&short_ref).expect_err("short refs fail closed");
    assert!(error.to_string().contains("canonical content ref"));
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn reference_denials_nest_the_shell_failure_text() {
    let error = parse_service_manifest(&manifest_with_refs("blake3:short", &["blake3:short"])).expect_err("short");
    assert_eq!(
        error.to_string(),
        "expected canonical content ref for owner, got blake3:short: invalid harness artifact: content ref must be \
         blake3:<64 lowercase hex chars>, got blake3:short"
    );
    assert!(error.shell_display().starts_with("invalid harness artifact: expected canonical content ref"));
}

fn kind(record: &ServiceRecord) -> &'static str {
    match record {
        ServiceRecord::Manifest(_) => "manifest",
        ServiceRecord::Demand(_) => "demand",
        ServiceRecord::Status(_) => "status",
        ServiceRecord::Supervisor(_) => "supervisor",
        ServiceRecord::Link(_) => "link",
        ServiceRecord::Monitor(_) => "monitor",
        ServiceRecord::RestartPolicy(_) => "restart-policy",
        ServiceRecord::RestartDecision(_) => "restart-decision",
        ServiceRecord::LifecycleReceipt(_) => "lifecycle",
        ServiceRecord::CleanupReceipt(_) => "cleanup",
    }
}

// r[verify molten.sam_service_records_ledger.spec.canonical_records]
// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_record_variants_roundtrip() {
    let expected = [
        "manifest",
        "demand",
        "status",
        "supervisor",
        "link",
        "monitor",
        "restart-policy",
        "restart-decision",
        "lifecycle",
        "cleanup",
    ];
    let kinds: Vec<&str> = case()
        .iter()
        .map(|value| kind(&parse_service_record(&decode(value)).expect("service record")))
        .collect();
    assert_eq!(kinds, expected);
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn unknown_and_misshapen_values_are_denied_with_the_shell_messages() {
    let unknown = parse_service_record(&string("service manifest id=svc:web")).expect_err("summary text");
    assert_eq!(unknown.to_string(), "unknown service record schema");
    let short = record("service-demand-v1", vec![string("molten.service.demand.v1")]);
    let error = parse_service_demand(&short).expect_err("short demand");
    assert_eq!(error.to_string(), "expected <service-demand-v1 ...>");
    let mut fields = vec![string("molten.service.other.v1")];
    fields.extend((0..6).map(|_| record("none", Vec::new())));
    let error = parse_service_demand(&record("service-demand-v1", fields)).expect_err("other schema");
    assert_eq!(
        error.to_string(),
        "expected service demand schema molten.service.demand.v1, got molten.service.other.v1"
    );
}

// r[verify molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
#[test]
fn service_summary_text_names_the_record_and_marks_redaction() {
    let core = base();
    let plain = service_summary_text(&core.status, false).expect("status summary");
    assert_eq!(plain, format!("service status service=svc:web state=ready readiness=1 ref={}", core.status_ref));
    let redacted = service_summary_text(&core.status, true).expect("redacted summary");
    assert_eq!(redacted, format!("{plain} redacted=true"));
    assert!(service_summary_text(&string(&plain), false).is_err());
}
