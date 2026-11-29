// r[verify molten.resources.no_std_retention_and_resources_kernels]

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::digest::*;
use crate::failure::*;
use crate::port::*;
use crate::review::attest::*;
use crate::review::disclosure::*;
use crate::review::manifest::*;
use crate::review::scrub::*;
use crate::review::survey::*;
use crate::vocab::*;

mod streaming;

/// A tombstone `parse_tombstone` accepts, for `object_ref`.
fn tombstone(object_ref: &str) -> PackedValue {
    record("retention-tombstone-v1", vec![
        string(molten_preserves_core::schema::RETENTION_TOMBSTONE_SCHEMA),
        record("object", vec![string(object_ref), string("blob")]),
        record("class", vec![string(CLASS_DEBUG_TRACE)]),
        record("action", vec![string(ACTION_TOMBSTONE)]),
        record("receipt", vec![string(crate::tests::token("receipt"))]),
        record("policy", vec![refs_sequence(&[crate::tests::token("policy")])]),
        record("evidence", vec![refs_sequence(&[crate::tests::token("evidence")])]),
        record("public-metadata", vec![sequence(Vec::new())]),
        checks_value(&[("audit-visible-tombstone", "pass")]),
    ])
}

/// A store holding a tombstone for the candidate and one for an unrelated object.
struct Fixture {
    store: crate::tests::MemoryStore,
    object_ref: String,
    listed: String,
}

impl Fixture {
    fn new() -> Self {
        let mut store = crate::tests::MemoryStore::default();
        let object_ref = crate::tests::token("candidate");
        let listed = store.insert(Directory::Tombstones, &tombstone(&object_ref));
        store.insert(Directory::Tombstones, &tombstone(&crate::tests::token("bystander")));
        Self {
            store,
            object_ref,
            listed,
        }
    }

    fn filter(&self, action: Option<&'static str>) -> CandidateExplainInput<'_> {
        CandidateExplainInput {
            object_ref: &self.object_ref,
            object_kind: None,
            retention_class: None,
            action,
            subsystem: None,
        }
    }

    fn explain(&self, action: Option<&'static str>) -> CandidateExplain {
        explain_candidate(&self.store, &self.filter(action)).expect("explain")
    }

    fn bundle(&self) -> CandidateBundle {
        candidate_bundle(&self.explain(None), core::slice::from_ref(&self.listed), &[]).expect("bundle")
    }
}

#[test]
fn explain_without_evidence_has_the_old_layout() {
    let fixture = Fixture::new();
    let explain = fixture.explain(Some(ACTION_DELETE));
    let none = || record("none", Vec::new());
    let mut fields = vec![
        string(molten_preserves_core::schema::RETENTION_CANDIDATE_EXPLAIN_SCHEMA),
        record("object", vec![string(&fixture.object_ref), none()]),
        record("filters", vec![
            record("class", vec![none()]),
            record("action", vec![record("some", vec![string(ACTION_DELETE)])]),
            record("subsystem", vec![none()]),
        ]),
    ];
    let lists = "pins admissions remote-clearances remote-clearance-imports gc-plans gc-applies gc-executes";
    let labels = lists.split(' ').chain("gc-audits retention-receipts tombstones".split(' '));
    fields.extend(labels.map(|label| record(label, vec![sequence(Vec::new())])));
    fields.push(record("diagnostics", vec![refs_sequence(&["retention-candidate-no-known-evidence"])]));
    fields.push(checks_value(&[
        ("read-only-explain", "pass"),
        ("catalog-discovery-only", "pass"),
        ("normal-admission-still-required", "pass"),
        ("plan-apply-execute-still-required", "pass"),
        ("remote-clearance-import-still-required", "pass"),
    ]));
    assert_eq!(explain.value, record("retention-candidate-explain-v1", fields));
}

#[test]
fn explain_denies_bad_filters_and_unreadable_artifacts() {
    let mut fixture = Fixture::new();
    let mut filter = fixture.filter(None);
    filter.retention_class = Some("forever");
    let denial = KernelError::invalid_harness("unsupported retention class forever");
    assert_eq!(explain_candidate(&fixture.store, &filter), Err(PortError::Kernel(denial)));
    filter = fixture.filter(None);
    filter.object_ref = "not-a-ref";
    let bad_ref = explain_candidate(&fixture.store, &filter);
    assert!(matches!(bad_ref, Err(PortError::Kernel(KernelError::View(_)))), "{bad_ref:?}");
    let junk = crate::tests::token("junk");
    fixture.store.insert_as(Directory::Tombstones, &junk, &record("junk", Vec::new()));
    let denial = KernelError::invalid_harness("expected <retention-tombstone-v1 ...>");
    assert_eq!(explain_candidate(&fixture.store, &fixture.filter(None)), Err(PortError::Kernel(denial)));
}

#[test]
fn explain_and_bundle_values_round_trip_and_reject_bad_parts() {
    let fixture = Fixture::new();
    let explain = fixture.explain(None);
    assert_eq!(explain.tombstone_refs, std::slice::from_ref(&fixture.listed));
    assert_eq!((explain.pin_refs.len(), explain.diagnostics.len()), (0, 0));
    assert_eq!(parse_candidate_explain(&explain.value), Ok(explain.clone()));
    let bundle = fixture.bundle();
    assert_eq!(parse_candidate_bundle(&bundle.value), Ok(bundle.clone()));
    assert_eq!((&bundle.explain_ref, &bundle.tombstone_refs), (&explain.explain_ref, &explain.tombstone_refs));
    assert_eq!(expected_refs(&bundle), Ok(vec![fixture.listed.clone()]));
    assert_eq!(ARTIFACT_DIRS.join(" "), "gc-plans gc-applies gc-executes gc-audits receipts tombstones");
    let empty_note = KernelError::invalid_harness("retention bundle diagnostics cannot be empty");
    assert_eq!(candidate_bundle(&explain, &[], &[String::new()]), Err(empty_note));
    assert!(candidate_bundle(&explain, &["blake3:nope".to_string()], &[]).is_err());
    let PackedValue::Record(mut tampered) = bundle.value.clone() else {
        panic!("a bundle is a record")
    };
    tampered.fields[12] = checks_value(&[("read-only-export", "pass")]);
    let denial = KernelError::invalid_harness("retention candidate bundle missing pass check bundle-is-not-authority");
    assert_eq!(parse_candidate_bundle(&PackedValue::Record(tampered)), Err(denial));
}

#[test]
fn public_profile_denies_sensitive_markers_and_other_profiles_pass() {
    let fixture = Fixture::new();
    let bundle = fixture.bundle();
    let path = "/artifacts/tombstones/leak.preserves";
    let leak = (path.to_string(), record("note", vec![string("secret")]));
    let scanned = vec![(String::from("/explain"), fixture.explain(None).value), leak.clone()];
    let marker = bundle_marker_ref(&bundle.bundle_ref, &format!("{path}/0"), "secret");
    let public = profile_candidate_bundle(CandidateBundleExportProfile::Public, &bundle, &scanned).expect("public");
    assert_eq!((public.decision.as_str(), public.loss_classification.as_str()), ("deny", "deny-sensitive"));
    assert_eq!(public.marker_refs, vec![marker.clone()]);
    assert_eq!(public.diagnostics, ["retention-bundle-public-sensitive-markers:1"]);
    assert_eq!(parse_candidate_bundle_profile(&public.value), Ok(public.clone()));
    let clean = profile_candidate_bundle(CandidateBundleExportProfile::Public, &bundle, &scanned[..1]).expect("clean");
    assert_eq!((clean.decision.as_str(), clean.marker_refs.len(), clean.diagnostics.len()), ("pass", 0, 0));
    let internal = profile_candidate_bundle(CandidateBundleExportProfile::Internal, &bundle, &scanned).expect("int");
    assert_eq!((internal.decision.as_str(), internal.marker_refs.len()), ("pass", 0));
    let twice = [scanned, vec![leak]].concat();
    let diagnostic = profile_candidate_bundle(CandidateBundleExportProfile::Diagnostic, &bundle, &twice).expect("diag");
    assert_eq!((diagnostic.decision.as_str(), diagnostic.marker_refs.clone()), ("pass", vec![marker]));
    assert_eq!(diagnostic.diagnostics, ["retention-bundle-diagnostic-redacted-markers:1"]);
}

#[test]
fn diagnostic_redaction_replaces_records_and_strings_and_copies_sets() {
    let bundle_ref = crate::tests::token("bundle");
    let mut set = molten_preserves_core::model::collections::PackedSet::new();
    set.insert(record("secret", Vec::new()));
    let seq = sequence(vec![record("credential", vec![string("x")]), string("ok")]);
    let set_value = PackedValue::Set(set);
    let value = record("note", vec![string("secret"), seq, set_value.clone(), symbol("secret")]);
    let mut markers = Vec::new();
    let redacted = redacted_value(&value, "/p", &bundle_ref, &mut markers).expect("redact");
    let first = bundle_marker_ref(&bundle_ref, "/p/0", "secret");
    let second = bundle_marker_ref(&bundle_ref, "/p/1/0", "credential");
    let marker = |reference: &str| record("retention-bundle-redaction-marker", vec![string(reference)]);
    let seq = sequence(vec![marker(&second), string("ok")]);
    let expected = record("note", vec![marker(&first), seq, set_value, symbol("secret")]);
    assert_eq!(redacted, expected);
    assert_eq!(markers, vec![first, second]);
    let mut collected = Vec::new();
    collect_sensitive_markers(&value, "/p", &bundle_ref, &mut collected).expect("scan");
    assert_eq!(collected, markers);
    let mut untouched = Vec::new();
    assert_eq!(redacted_value(&expected, "/p", &bundle_ref, &mut untouched), Ok(expected.clone()));
    assert!(untouched.is_empty());
}

#[test]
fn verify_notes_name_missing_unlisted_and_duplicate_refs() {
    let fixture = Fixture::new();
    let explain = fixture.explain(None);
    let (listed, extra) = (fixture.listed.clone(), crate::tests::token("extra"));
    let doubled = candidate_bundle(&explain, &[listed.clone(), listed.clone(), extra.clone()], &[]).expect("bundle");
    let mut notes = Vec::new();
    let expected = expected_ref_notes(&doubled, &expected_refs(&doubled).expect("refs"), &mut notes).expect("notes");
    assert_eq!(expected.into_iter().collect::<Vec<_>>(), vec![listed.clone()]);
    let duplicate = format!("retention-bundle-duplicate-manifest-ref:{listed}");
    assert_eq!(notes, [duplicate, format!("retention-bundle-manifest-unreferenced-ref:{extra}")]);
    let empty = candidate_bundle(&explain, &[], &[]).expect("bundle");
    let mut notes = Vec::new();
    expected_ref_notes(&empty, core::slice::from_ref(&listed), &mut notes).expect("notes");
    assert_eq!(notes, [format!("retention-bundle-manifest-missing-ref:{listed}")]);
    let mut notes = Vec::new();
    file_ref_notes(&fixture.bundle(), core::slice::from_ref(&extra), &mut notes).expect("notes");
    let missing = format!("retention-bundle-listed-ref-missing-file:{listed}");
    assert_eq!(notes, [missing, format!("retention-bundle-unlisted-file-ref:{extra}")]);
    let mut notes = Vec::new();
    let refs = [&extra, &listed, &extra, &listed, &listed].map(String::clone);
    duplicate_ref_diagnostics(&refs, "p", &mut notes).expect("notes");
    let mut want = vec![format!("p:{listed}"), format!("p:{extra}")];
    want.sort();
    assert_eq!(notes, want);
}

#[test]
fn scope_notes_and_verify_record_follow_the_old_order() {
    let fixture = Fixture::new();
    let bundle = fixture.bundle();
    let mut notes = Vec::new();
    bundle_scope_diagnostics(&bundle, &fixture.explain(None), &mut notes).expect("notes");
    assert!(notes.is_empty());
    bundle_scope_diagnostics(&bundle, &fixture.explain(Some(ACTION_DELETE)), &mut notes).expect("notes");
    let want = [
        "retention-bundle-explain-ref-mismatch",
        "retention-bundle-action-mismatch",
        "retention-bundle-tombstone-refs-mismatch",
    ];
    assert_eq!(notes, want);
    let files = core::slice::from_ref(&fixture.listed);
    let verify = candidate_bundle_verify(&bundle, "deny", files, &notes).expect("verify");
    assert_eq!(parse_candidate_bundle_verify(&verify.value), Ok(verify.clone()));
    assert_eq!((verify.decision.as_str(), verify.bundle_ref.as_str()), ("deny", bundle.bundle_ref.as_str()));
    let denial = KernelError::invalid_harness("unsupported retention admission decision maybe");
    assert_eq!(candidate_bundle_verify(&bundle, "maybe", files, &[]), Err(denial));
    let stored = tombstone(&fixture.object_ref);
    let kinds = ["tombstones", "receipts", "pins"].map(|dir_name| artifact_kind_matches(dir_name, &stored));
    assert_eq!(kinds, [true, false, false]);
}

#[test]
fn summary_renders_each_artifact_kind() {
    let fixture = Fixture::new();
    let explain = fixture.explain(None);
    let (object, listed) = (&fixture.object_ref, &fixture.listed);
    let counts = "pins=0 admissions=0 clearances=0 plans=0 applies=0 executes=0 audits=0 receipts=0 tombstones=1";
    let filters = "kind=any class=any action=any subsystem=any";
    let explain_line = format!(
        "retention candidate explain ref={} object={object} {filters} {counts} diagnostics=",
        explain.explain_ref
    );
    assert_eq!(summary(&explain.value), Ok(explain_line));
    let bundle = fixture.bundle();
    let profile = profile_candidate_bundle(CandidateBundleExportProfile::Diagnostic, &bundle, &[]).expect("profile");
    let profile_line = format!(
        "retention candidate bundle profile ref={} decision=pass profile=diagnostic loss=diagnostic-redacted-view \
         bundle={} markers=0 diagnostics=retention-bundle-diagnostic-redacted-markers:0",
        profile.profile_ref, bundle.bundle_ref
    );
    assert_eq!(summary(&profile.value), Ok(profile_line));
    let receipt = crate::tests::token("receipt");
    let tombstone_line = format!(
        "retention tombstone ref={listed} object={object} class=debug-trace action=tombstone receipt={receipt}"
    );
    assert_eq!(summary(&tombstone(object)), Ok(tombstone_line));
    let unsupported = KernelError::invalid_harness("unsupported retention artifact");
    assert_eq!(summary(&record("junk", Vec::new())), Err(unsupported));
}

/// Our markers for `value` at `/v`.
fn ours(value: &PackedValue) -> Vec<String> {
    let mut markers = Vec::new();
    collect_sensitive_markers(value, "/v", &crate::tests::token("bundle"), &mut markers).expect("scan");
    markers
}

fn theirs(value: &PackedValue) -> Option<String> {
    let found = molten_preserves_core::inspect::catalog::find_sensitive(value).expect("walk");
    found.map(|found| found.token)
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
    let plain = record("secret", vec![string("x")]);
    let marker = bundle_marker_ref(&crate::tests::token("bundle"), "/v", "secret");
    assert_eq!((ours(&plain), theirs(&plain)), (vec![marker], secret));
    let tokens = "secret confidential credential private encrypted-ref encrypted-ref-v1 secret-ref-v1";
    assert!(tokens.split(' ').chain([CLASS_PRIVATE_SECRET_REF]).all(is_sensitive_token));
    assert_eq!(["Secret", "secrets", ""].map(is_sensitive_token), [false; 3]);
}
