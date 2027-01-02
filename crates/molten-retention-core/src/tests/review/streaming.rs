// r[verify molten.resources.no_std_retention_and_resources_kernels]
//! The disclosure scan the export shell drives one member at a time, as the pre-extraction export
//! read and scanned each artifact before reading the next.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::review::disclosure::*;

/// A member carrying more sensitive strings than the marker bound admits, nested so that no single
/// sequence passes the per-value children bound (`MAX_REFS` as well).
fn flood() -> PackedValue {
    let half = usize::try_from(crate::vocab::MAX_REFS).expect("bound fits usize") / 2;
    sequence(vec![sequence(vec![string("secret"); half]); 3])
}

#[test]
fn the_marker_bound_denies_at_the_member_that_crosses_it() {
    let fixture = super::Fixture::new();
    let bundle = fixture.bundle();
    let mut scan = ExportScan::start(CandidateBundleExportProfile::Public, &bundle).expect("start");
    assert!(scan.scans_members());
    scan.scan("/explain", &fixture.explain(None).value).expect("explain scans");
    let error = scan.scan("/artifacts/tombstones/flood.preserves", &flood()).expect_err("bound");
    // The pre-extraction `crate::bounded::ensure_count_at_most` text under the old marker label.
    let expected = "invalid harness artifact: retention bundle profile markers count 4097 exceeds maximum 4096";
    assert_eq!(error.failure_text(), expected);
}

#[test]
fn an_internal_scan_ignores_its_members() {
    let fixture = super::Fixture::new();
    let bundle = fixture.bundle();
    let mut scan = ExportScan::start(CandidateBundleExportProfile::Internal, &bundle).expect("start");
    assert!(!scan.scans_members());
    scan.scan("/artifacts/tombstones/flood.preserves", &flood()).expect("internal scans nothing");
    let profile = scan.finish().expect("profile");
    assert_eq!((profile.decision.as_str(), profile.marker_refs.len()), ("pass", 0));
}

#[test]
fn members_scanned_one_at_a_time_mark_their_own_paths() {
    let fixture = super::Fixture::new();
    let bundle = fixture.bundle();
    let path = "/artifacts/tombstones/leak.preserves";
    let mut scan = ExportScan::start(CandidateBundleExportProfile::Public, &bundle).expect("start");
    scan.scan("/explain", &fixture.explain(None).value).expect("explain scans");
    scan.scan(path, &record("note", vec![string("secret")])).expect("leak scans");
    let profile = scan.finish().expect("profile");
    let marker = crate::review::scrub::bundle_marker_ref(crate::review::scrub::MarkerTarget {
        bundle_ref: &bundle.bundle_ref,
        path: &format!("{path}/0"),
        token: "secret",
    });
    assert_eq!((profile.decision.as_str(), profile.marker_refs), ("deny", vec![marker]));
}

/// Our markers for `value` at `/v`.
fn ours(value: &PackedValue) -> Vec<String> {
    let (mut markers, bundle_ref) = (Vec::new(), crate::tests::token("bundle"));
    let target = crate::review::scrub::BundleScanTarget {
        path: "/v",
        bundle_ref: &bundle_ref,
    };
    crate::review::scrub::collect_sensitive_markers(value, target, &mut markers).expect("scan");
    markers
}

fn theirs(value: &PackedValue) -> Option<String> {
    molten_preserves_core::inspect::catalog::find_sensitive(value)
        .expect("walk")
        .map(|found| found.token)
}

#[test]
fn marker_scan_is_not_the_catalog_sensitive_scan() {
    let secret = Some("secret".to_string());
    let flagged_string = record("note", vec![string("secret")]);
    assert_eq!((ours(&flagged_string).len(), theirs(&flagged_string)), (1, None));
    let symbol_field = record("note", vec![symbol("secret")]);
    assert_eq!((ours(&symbol_field).len(), theirs(&symbol_field)), (0, secret.clone()));
    let versioned_label = record("secret-ref-v1", Vec::new());
    assert_eq!((ours(&versioned_label).len(), theirs(&versioned_label)), (1, None));
    let mut set = molten_preserves_core::model::collections::PackedSet::new();
    set.insert(record("secret", Vec::new()));
    let inside_set = record("note", vec![PackedValue::Set(set)]);
    assert_eq!((ours(&inside_set).len(), theirs(&inside_set)), (0, secret.clone()));
    let (plain, bundle_ref) = (record("secret", vec![string("x")]), crate::tests::token("bundle"));
    let marker = crate::review::scrub::bundle_marker_ref(crate::review::scrub::MarkerTarget {
        bundle_ref: &bundle_ref,
        path: "/v",
        token: "secret",
    });
    assert_eq!((ours(&plain), theirs(&plain)), (vec![marker], secret));
    let tokens = "secret confidential credential private encrypted-ref encrypted-ref-v1 secret-ref-v1";
    assert!(
        tokens
            .split(' ')
            .chain([crate::vocab::CLASS_PRIVATE_SECRET_REF])
            .all(crate::review::scrub::is_sensitive_token)
    );
    assert_eq!(["Secret", "secrets", ""].map(crate::review::scrub::is_sensitive_token), [false; 3]);
}
