//! Short-id resolution over the registry, redacted and ledger views, and the identity property.

use super::support::*;
use crate::inventory::*;

fn resolve(
    registry: &std::path::Path,
    prefix: &str,
    min_chars: usize,
    hidden_refs: Vec<String>,
) -> crate::inventory::ShortIdResolution {
    crate::inventory::resolve_short_id(registry, None, &ShortIdInput {
        prefix: prefix.to_string(),
        min_chars,
        visibility: VisibilityInput {
            hidden_refs,
            ..VisibilityInput::default()
        },
    })
    .expect("short id resolution receipt")
}

/// Two installed refs whose first digest characters collide.
fn colliding_refs(registry: &std::path::Path) -> (String, String) {
    let mut refs_by_first_hex = Vec::<(char, String)>::with_capacity(32);
    for index in 0..32 {
        let installed = install_fixture(registry, "doc", parse_text(&format!("<doc {index}>")), &[], &[]);
        let first_hex = char::from(installed.artifact_ref.as_bytes()[7]);
        if let Some((_, existing_ref)) = refs_by_first_hex.iter().find(|(hex, _)| *hex == first_hex) {
            return (existing_ref.clone(), installed.artifact_ref);
        }
        refs_by_first_hex.push((first_hex, installed.artifact_ref));
    }
    panic!("fixture collision within hex alphabet");
}

#[test]
fn short_id_resolution_denies_too_short_ambiguous_and_hidden_candidates() {
    let registry = temp_dir("catalog-short").join("registry");
    let (first_ref, second_ref) = colliding_refs(&registry);
    let shared_prefix = first_ref[7..8].to_string();
    assert_eq!(resolve(&registry, &shared_prefix, DEFAULT_SHORT_ID_MIN_LENGTH, Vec::new()).decision, "deny");
    let ambiguous = resolve(&registry, &shared_prefix, 0, Vec::new());
    assert_eq!(ambiguous.decision, "deny");
    assert!(ambiguous.candidates.len() >= 2);
    let visible = resolve(&registry, &shared_prefix, 0, vec![second_ref]);
    assert_eq!(visible.full_ref.as_deref(), Some(first_ref.as_str()));
}

#[test]
fn short_id_resolution_rejects_malformed_ref_shapes_and_uppercase_prefixes() {
    let registry = temp_dir("catalog-short-canonical").join("registry");
    let artifact = install_fixture(&registry, "doc", parse_text("<doc \"canonical\">"), &[], &[]);
    let malformed_ref = resolve(&registry, "blake3:", 0, Vec::new());
    assert_eq!((malformed_ref.decision.as_str(), malformed_ref.candidates.len()), ("deny", 0));
    assert!(to_text(&malformed_ref.value).contains("malformed full content ref"));
    let uppercase = resolve(&registry, "ABCDEF", 0, Vec::new());
    assert_eq!((uppercase.decision.as_str(), uppercase.candidates.len()), ("deny", 0));
    assert!(to_text(&uppercase.value).contains("lowercase hex"));
    let hidden_only = resolve(&registry, &artifact.artifact_ref[7..19], 0, vec![artifact.artifact_ref.clone()]);
    assert_eq!(
        (hidden_only.decision.as_str(), hidden_only.candidates.len(), hidden_only.full_ref),
        ("deny", 0, None)
    );
    let full_ref = resolve(&registry, &artifact.artifact_ref, DEFAULT_SHORT_ID_MIN_LENGTH, Vec::new());
    assert_eq!((full_ref.decision.as_str(), full_ref.full_ref), ("pass", Some(artifact.artifact_ref)));
}

#[test]
fn view_redacts_sensitive_payloads_before_rendering() {
    let registry = temp_dir("catalog-redact").join("registry");
    let secret = install_fixture(&registry, "doc", parse_text("<doc <secret \"do-not-render\">>"), &[], &[]);
    let viewed = crate::inventory::view(&registry, None, &ViewInput {
        reference: secret.artifact_ref,
        include_payload: true,
        redacted: true,
        visibility: VisibilityInput::default(),
    })
    .expect("view redacted");
    let text = to_text(&viewed.value);
    assert!(text.contains("redaction-marker-v1"));
    assert!(!text.contains("do-not-render"));
}

struct FindingKeySpec<'a> {
    key: &'a str,
    lint: &'a str,
    path: &'a str,
}

fn finding_key(spec: FindingKeySpec<'_>) -> super::support::IoValue {
    record("finding-key", vec![
        string(spec.key),
        string(spec.lint),
        string("molten"),
        string(spec.path),
        count_value(1),
    ])
}

fn octet_baseline(review_ref: &str) -> super::support::IoValue {
    record("octet-warning-baseline-v1", vec![
        string(crate::codec::OCTET_WARNING_BASELINE_SCHEMA),
        record("scope", vec![string("workspace")]),
        record("created-at", vec![string("2026-05-31T00:00:00Z")]),
        record("expires-at", vec![string("2026-06-30T00:00:00Z")]),
        record("octet-config-hash", vec![string("b3:config")]),
        record("octet-profile-hash", vec![string("b3:profile")]),
        record("toolchain", vec![string("rustc-test")]),
        record("source-snapshot", vec![string(test_ref("source-snapshot"))]),
        record("finding-keys", vec![sequence(vec![
            finding_key(FindingKeySpec {
                key: "b3:finding-a",
                lint: "no_unwrap",
                path: "src/main.rs:1",
            }),
            finding_key(FindingKeySpec {
                key: "b3:finding-b",
                lint: "bool_naming",
                path: "src/lib.rs:1",
            }),
        ])]),
        record("critical-finding-keys", vec![sequence(vec![string("b3:finding-a")])]),
        record("allowed-profiles", vec![sequence(vec![string("quarantine-ci")])]),
        record("burn-down", vec![
            record("total", vec![count_value(2)]),
            record("target-next", vec![count_value(1)]),
            record("deadline", vec![string("2026-06-30T00:00:00Z")]),
        ]),
        record("review-refs", vec![sequence(vec![string(review_ref)])]),
        checks_value(&["baseline-findings-keyed"]),
    ])
}

#[test]
fn view_renders_octet_baseline_quarantine_metadata() {
    let dir = temp_dir("catalog-octet-baseline");
    let (registry, ledger_root) = (dir.join("registry"), dir.join("ledger"));
    std::fs::create_dir_all(&registry).expect("create registry");
    let review_ref = test_ref("octet-review");
    let imported =
        crate::journal::import_artifact(&ledger_root, &octet_baseline(&review_ref)).expect("import baseline");
    let viewed = crate::inventory::view(&registry, Some(&ledger_root), &ViewInput {
        reference: imported.artifact_ref,
        include_payload: true,
        redacted: true,
        visibility: VisibilityInput::default(),
    })
    .expect("view octet baseline");
    let text = to_text(&viewed.value);
    let review_label = format!("octet-review-ref:{review_ref}");
    let needles = [
        "octet-baseline:warning-quarantine",
        "octet-baseline-findings:2",
        "octet-baseline-critical:1",
        "octet-baseline-expires-at:2026-06-30T00:00:00Z",
        "octet-baseline-burn-down-target-next:1",
        review_label.as_str(),
    ];
    for needle in needles {
        assert!(text.contains(needle), "missing {needle}");
    }
}

fn list_docs(registry: &std::path::Path) -> crate::inventory::QueryResult {
    crate::inventory::list(registry, None, &ListInput {
        kind: Some("doc".to_string()),
        visibility: VisibilityInput::default(),
    })
    .expect("list docs")
}

// Durable catalog installs cost about 2 s per case under parallel tests and up to 7 s when the CI
// builder is saturated (12 cases took 24 s; 6 cases took 43 s). Hegel's TooSlow window (10 valid
// cases in 30 s) is therefore load-dependent. The run is bounded explicitly instead: 6 derandomized
// cases with TooSlow suppressed.
#[hegel::test(
    test_cases = 6,
    derandomize = true,
    database = None,
    suppress_health_check = [hegel::HealthCheck::TooSlow]
)]
fn hegel_catalog_identity_short_ids_and_visibility_are_stable(tc: hegel::TestCase) {
    let salt = tc.draw(hegel::generators::integers::<u64>().min_value(0).max_value(1_000_000));
    let registry = temp_dir("catalog-hegel").join("registry");
    let installed = install_fixture(&registry, "doc", record("doc", vec![string(format!("payload-{salt}"))]), &[], &[]);
    let first = list_docs(&registry);
    crate::objects::set_name_pointer(&registry, &crate::objects::SetNamePointerInput {
        pointer_kind: "name",
        name: &format!("display-{salt}"),
        artifact_ref: &installed.artifact_ref,
        policy_refs: &[test_ref("policy")],
        evidence_refs: &[test_ref("evidence")],
    })
    .expect("set display name");
    let second = list_docs(&registry);
    assert_eq!(first.items.len(), second.items.len());
    assert!(first.items[0].collect_simple_record("catalog-summary-v1", None).is_some());
    let prefix = installed.artifact_ref[7..19].to_string();
    assert_eq!(resolve(&registry, &prefix, 8, Vec::new()).full_ref, Some(installed.artifact_ref.clone()));
    assert_eq!(resolve(&registry, &prefix, 8, vec![installed.artifact_ref]).decision, "deny");
}
