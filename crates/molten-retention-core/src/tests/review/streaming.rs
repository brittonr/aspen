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
    let marker = crate::review::scrub::bundle_marker_ref(&bundle.bundle_ref, &format!("{path}/0"), "secret");
    assert_eq!((profile.decision.as_str(), profile.marker_refs), ("deny", vec![marker]));
}
