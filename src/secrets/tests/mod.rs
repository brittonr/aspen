//! Root shell tests: the `IOValue` facade against refs captured from the pre-extraction root crate
//! (commit `493563368`), the structural marker scan against the text form it replaced, and the
//! fixture through the retention store.

mod surfaces;

use molten_preserves_core::model::*;

use super::*;

const FIXTURE_REPORT_REF: &str = "blake3:0ac6a1347ed145e6bc57d2679f5eb9083bdd81c16907cd8fbf7f17a5732d3d79";
const FIXTURE_CLEANUP_TOMBSTONE: &str = "blake3:f7d01cea8155948a71577abec9094f9f5fdc343a828c3cbcb20b3d9a81366cbe";
const POLICY: &str = "blake3:6d9a5a7e7b7f33c443f8edbe8c9f74af78e90ce8bf93517ff349be62a06f335a";
const SCHEMA: &str = "blake3:6e82bd173a8cf71cf65f7382b18a79987c49ba105d18ebd044ff045c77da664e";

fn text(source: &str) -> IoValue {
    crate::preserves_rail::parse_text(source).expect("text")
}

fn shell(value: &PackedValue) -> IoValue {
    crate::preserves_rail::iovalue_from_packed(value).expect("IOValue")
}

fn fixture_ref(label: &str) -> String {
    crate::preserves_rail::content_ref_from_bytes(label.as_bytes())
}

/// The text form of a redaction marker with the default redaction policy.
fn marker_text(reason: &str, commitment: &str, path: &str, receipt: &str) -> String {
    let checks = "<checks [<check \"safe-commitment-bound\" \"pass\">, <check \"receipt-bound\" \"pass\">, \
                  <check \"plaintext-omitted\" \"pass\">]>";
    format!(
        "<redaction-marker-v1 \"molten.secrets.redaction-marker.v1\" <reason \"{reason}\"> <commitment \"{commitment}\"> \
         <schema \"{SCHEMA}\"> <path \"{path}\"> <policy [\"{POLICY}\"]> <receipt \"{receipt}\"> {checks}>"
    )
}

/// Source text, profile, then the marker ref, reason, commitment, path, and receipt refs.
const REDACTED: [(&str, Option<&str>, [&str; 5]); 3] = [
    ("<credential \"do-not-render\">", None, [
        "blake3:f5944aea84543283de5cd9725a956b65804b16a892c7127b547aeb08e70ac1ae",
        "credential",
        "blake3:ca753bd8107236b961016069f0c02f16c0c45cd36354c4ce2ccd8653d3e7d35b",
        "blake3:e1bd50aa8d6f0d52fc19502831d8f90ea24c8be850a3b2757ced938f0dc08d6f",
        "blake3:6b60116ead88cfc7e8375beb62bf502178e461d7159b989a9fea429b3f20e3b9",
    ]),
    ("<wrapper \"<credential \\\"diagnostic-looking\\\">\">", None, [
        "blake3:3bf39ec6840a1fbddfcd08e8ab8ddb2be4aa713e910401f4566ab0e14d452a3e",
        "secret",
        "blake3:c6b4928e8af7c9d564f2caed3b734fbb0edb2154caa651adf540ae60c4024dac",
        "blake3:07eb33a3141940b0032fb38e0619837f24a3ab9f6a0031ec0f7fc4c8a523e9bc",
        "blake3:e165bbb5a6ddfc0e3cca207115c84e1a83b05bfee4ded80246e497aab6f76620",
    ]),
    ("{\"k\": <encrypted-ref \"x\">}", Some("parity-redaction-profile"), [
        "blake3:c965b396aae5a6d2a7cb348a894f52417da7b1d8911f60c1cd21cf291f837a89",
        "encrypted-ref",
        "blake3:1521cb38db5b30396a569e373b9d545ff3989c4860e004e2c8768aee7bba6e43",
        "blake3:f54c00815d0cff9dfb0e5a76dc4677238ef6c491504496d5bb52d2b4521b8e26",
        "blake3:527941fb025621511e4269dff16660d00eb80bcb7e5aa9524aa297f4d6b5bda3",
    ]),
];

#[test]
fn facade_redaction_matches_the_pre_extraction_text_and_bytes() {
    for (source, profile_label, [output_ref, reason, commitment, path, receipt]) in REDACTED {
        let profile = profile_label.map(fixture_ref);
        let value = text(source);
        let redacted = redacted_value(&value, profile.as_deref()).expect("redacted value");
        assert_eq!(crate::preserves_rail::canonical_hash(&redacted).expect("hash"), output_ref, "{source}");
        let rendered = redacted_text(&value, profile.as_deref()).expect("redacted text");
        assert_eq!(rendered, marker_text(reason, commitment, path, receipt), "{source}");
    }
    let credential_profile =
        redacted_text(&text("<credential \"do-not-render\">"), Some(&fixture_ref("parity-redaction-profile")));
    let receipt = "blake3:a53bb2b560ac98f12da0bdfb03131352a73f354fa9578abfcd6c4edfa0c4bed4";
    assert_eq!(
        credential_profile.expect("profile text"),
        marker_text("credential", REDACTED[0].2[2], REDACTED[0].2[3], receipt)
    );
}

#[test]
fn facade_passes_unmarked_values_through_with_their_annotations() {
    for source in [
        "<doc \"plain\">",
        "<'secret x' 1>",
        "<wrapper secret>",
        "<wrapper #\"<secret\">",
        "@<secret> <x 1>",
    ] {
        let value = text(source);
        let redacted = redacted_value(&value, None).expect("pass-through");
        let annotated = |item: &IoValue| preserves::write_iovalue_text(item, true).expect("annotated text");
        assert_eq!(annotated(&redacted), annotated(&value), "{source}");
        assert_eq!(redacted, value, "{source}");
        assert!(!contains_secret_marker(&value).expect("scan"), "{source}");
    }
}

/// The text rule the structural scan replaced: the text form contains `<label`.
fn text_marker(value: &IoValue) -> bool {
    let rendered = crate::preserves_rail::to_text(value).expect("text");
    molten_catalog_upgrades_core::secrets::SENSITIVE_RECORD_LABELS
        .iter()
        .any(|label| rendered.contains(&format!("<{label}")))
}

const FRAGMENTS: [&str; 16] = [
    "",
    "<",
    "secret",
    "credential",
    "conf",
    "idential",
    " ",
    "x",
    "-ref",
    "encrypted",
    "private",
    "'",
    "\\",
    "\"",
    "é",
    "1",
];

#[hegel::test(test_cases = 96)]
fn structural_marker_scan_agrees_with_the_text_form(tc: hegel::TestCase) {
    let token = (0..3).map(|_| tc.draw(hegel::generators::sampled_from(FRAGMENTS.as_slice()))).collect::<String>();
    let field = || molten_preserves_core::build::u64_value(1);
    let packed = match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(4)) {
        0 => PackedValue::record(PackedValue::symbol(&token), vec![field()]),
        1 => molten_preserves_core::build::record("wrapper", vec![PackedValue::string(&token)]),
        2 => molten_preserves_core::build::record("wrapper", vec![PackedValue::symbol(&token)]),
        3 => molten_preserves_core::build::record("wrapper", vec![PackedValue::ByteString(token.clone().into_bytes())]),
        _ => PackedValue::embedded(PackedValue::record(PackedValue::string(&token), vec![field()])),
    };
    let value = shell(&packed);
    assert_eq!(contains_secret_marker(&value).expect("scan"), text_marker(&value), "{token:?}");
}

#[test]
fn fixture_through_the_retention_store_matches_the_pre_extraction_refs() {
    let retention_root = crate::test_support::process_workspace("secrets-retention").expect("retention workspace");
    let run = run_secrets_fixture(retention_root.as_ref()).expect("fixture");
    assert_eq!(
        (run.report_ref.as_str(), run.cleanup.tombstone_ref.as_str()),
        (FIXTURE_REPORT_REF, FIXTURE_CLEANUP_TOMBSTONE)
    );
    assert_eq!((run.evidence_values.len(), run.cleanup.decision.as_str()), (23, "pass"));
    let summary = fixture_report_summary(&shell(&run.value)).expect("fixture summary");
    assert!(summary.contains("plaintext=redacted"));
    assert!(summary.ends_with(FIXTURE_REPORT_REF));
    let secret = parse_secret_ref(&shell(&run.secret.value)).expect("secret");
    assert_eq!(secret, run.secret);
    let marker = parse_redaction_marker(&shell(&run.marker.value)).expect("marker");
    assert_eq!(marker.marker_ref, run.marker.marker_ref);
    let expected = format!(
        "redaction-marker reason=credential commitment={} ref={}",
        run.marker.commitment_ref, run.marker.marker_ref
    );
    assert_eq!(secrets_summary(&shell(&run.marker.value)).expect("summary"), expected);
}

#[test]
fn facade_denials_keep_their_class_and_message() {
    let error = secrets_summary(&text("<unknown-kind 1>")).expect_err("unknown kind");
    assert_eq!(error.to_string(), "invalid harness artifact: not a secrets artifact");
    let error = redacted_value(&text("<secret 1>"), Some("bad-profile")).expect_err("bad profile");
    let expected = "invalid harness artifact: redaction profile ref must be a canonical content ref: invalid harness \
                    artifact: content ref must start with blake3:, got bad-profile";
    assert_eq!(error.to_string(), expected);
    let error = parse_secret_ref(&text("<secret-ref-v1>")).expect_err("shape");
    assert_eq!(error.to_string(), "invalid harness artifact: expected <secret-ref-v1 ...> with arity 11");
}
