//! Shell tests of the service record facade: text round trips and text-built denials, ledger and
//! catalog classification, summary redaction, and byte parity through the `IOValue` wrappers. The
//! pure record tests live with the kernel in `molten-service-fsm-core`.

use super::*;

#[path = "tests/fixtures.rs"]
mod fixtures;
#[path = "tests/parity.rs"]
mod parity;

use fixtures::*;

type ListInput = crate::catalog::ListInput;
type VisibilityInput = crate::catalog::VisibilityInput;

fn parse_text(source: &str) -> Result<IoValue> {
    crate::preserves_rail::parse_text(source)
}

fn to_text(value: &IoValue) -> Result<String> {
    crate::preserves_rail::to_text(value)
}

#[test]
fn service_manifest_roundtrips_with_stable_ref() {
    let value = service_manifest_value(&manifest_input()).expect("manifest value");
    let parsed = parse_service_manifest(&value).expect("parse manifest");
    let rendered = to_text(&value).expect("render manifest");
    let reparsed = parse_text(&rendered).expect("parse rendered manifest");
    assert_eq!(parsed.service_id, "svc:web");
    assert_eq!(parsed.dependencies, vec!["svc:db".to_string()]);
    assert_eq!(parsed.manifest_ref, canonical_hash(&reparsed));
}

#[test]
// r[verify molten.sam_service_records_ledger.spec.explicit_boundaries]
fn service_manifest_requires_explicit_boundaries() {
    let mut input = manifest_input();
    input.policy_refs.clear();
    let error = service_manifest_value(&input).expect_err("missing policy denied");
    assert!(error.to_string().contains("service policy refs"));

    let malformed = parse_text(
        "<service-manifest-v1 \"molten.service.manifest.v1\" <service-id \"svc:web\"> \
         <owner \"not-a-ref\"> <target \"not-a-ref\"> <requires []> <provides []> \
         <restart-policy \"not-a-ref\"> <policy []> <resource []> <effect-profile []> \
         <checks [<check \"explicit-authority\" \"pass\"> <check \"policy-resource-effect-declared\" \"pass\">]>>",
    )
    .expect("parse malformed manifest");
    assert!(parse_service_manifest(&malformed).is_err());

    let short_ref = parse_text(
        "<service-manifest-v1 \"molten.service.manifest.v1\" <service-id \"svc:web\"> \
         <owner \"blake3:short\"> <target \"blake3:short\"> <requires []> <provides []> \
         <restart-policy \"blake3:short\"> <policy [\"blake3:short\"]> <resource [\"blake3:short\"]> \
         <effect-profile [\"blake3:short\"]> \
         <checks [<check \"explicit-authority\" \"pass\"> <check \"policy-resource-effect-declared\" \"pass\">]>>",
    )
    .expect("parse short-ref manifest");
    let error = parse_service_manifest(&short_ref).expect_err("short refs fail closed");
    assert!(error.to_string().contains("canonical content ref"));
}

#[test]
fn ledger_and_catalog_classify_service_records() {
    let dir = temp_dir("service-catalog");
    let catalog_root = dir.join("registry");
    let ledger_root = dir.join("ledger");
    let manifest = service_manifest_value(&manifest_input()).expect("manifest");
    let imported = crate::ledger::import_artifact(&ledger_root, &manifest).expect("ledger import");
    assert_eq!(imported.artifact_kind, "service-manifest");
    let listed = crate::catalog::list(&catalog_root, Some(&ledger_root), &ListInput {
        kind: Some("service-manifest".to_string()),
        visibility: VisibilityInput::default(),
    })
    .expect("catalog list service manifest");
    assert_eq!(listed.items.len(), 1);
    let rendered = to_text(&listed.value).expect("render catalog result");
    assert!(rendered.contains("ledger-kind:service-manifest"));
    let kind = crate::preserves_rail::record("kind", vec![crate::preserves_rail::string("service-manifest")]);
    let request = crate::catalog_mcp::mcp_request_value("catalog.list", vec![kind]).expect("MCP request");
    let mcp = crate::catalog_mcp::call(&catalog_root, Some(&ledger_root), &request).expect("MCP list service manifest");
    assert_eq!(mcp.decision, "pass");
    assert!(to_text(&mcp.response_value).expect("render MCP response").contains("service-manifest"));
}

#[test]
// r[verify molten.sam_service_records_ledger.spec.catalog_redaction]
fn service_summary_redacts_secret_markers_and_is_not_parseable_evidence() {
    let lifecycle = parse_text(
        "<service-lifecycle-receipt-v1 \"molten.service.lifecycle-receipt.v1\" \
         <operation \"fail\"> <decision \"diagnostic\"> <service-id \"svc:web\"> \
         <manifest <none>> <status <none>> <authority []> <resource []> <effect-profile []> \
         <supervision []> <diagnostics [\"<secret do-not-render>\"]> \
         <checks [<check \"canonical-receipt\" \"pass\"> <check \"decision-before-side-effects\" \"pass\"> \
         <check \"text-not-evidence\" \"pass\">]>>",
    )
    .expect("parse secret lifecycle");
    let summary = service_summary(&lifecycle).expect("service summary");
    assert!(summary.contains("redacted=true"));
    assert!(!summary.contains("do-not-render"));
    let summary_value = parse_text(&format!("\"{summary}\"")).expect("parse summary string");
    assert!(parse_service_record(&summary_value).is_err());
}

fn temp_dir(label: &str) -> std::path::PathBuf {
    crate::test_support::cleanup_stale_molten_temp_dirs();
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let id = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("molten-{label}-{}-{id}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).expect("remove stale temp dir");
    }
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}
