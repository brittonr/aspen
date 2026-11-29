//! Evidence bundle assembly and verification over in-memory artifacts; every validation has an
//! admitted and a refused case.

use molten_coordination_core::registry::PRODUCTION_EVIDENCE_CLASSES;

type Files = std::collections::BTreeMap<String, Vec<u8>>;
type SummaryEdit = fn(&mut serde_json::Value);

const ENV: &str = "onix-home-lan-3host-v1";
const REV: &str = "0123456789abcdef0123456789abcdef01234567";

fn summary(environment: &str, run_id: &str, edit: impl FnOnce(&mut serde_json::Value)) -> Vec<u8> {
    let mut value = serde_json::json!({
        "schema": super::SUMMARY_SCHEMA, "run_id": run_id, "environment": environment,
        "aspen_rev": REV, "mode": "live", "production_admission": "denied", "scenario": "leader-kill",
        "classification": "bounded-live-valid", "checker_verdict": "valid", "exit": {"code": 0},
    });
    edit(&mut value);
    serde_json::to_vec(&value).expect("summary json")
}

fn locator(role: &str, path: &str) -> super::bundle::Locator {
    super::bundle::Locator {
        role: role.into(),
        path: path.into(),
    }
}

/// Two runs listed out of canonical order, each with a campaign summary and one other artifact.
fn fixture(environment: &str) -> (super::bundle::Input, Files) {
    let files = Files::from([
        ("run-a/summary.json".into(), summary(environment, "run-a", |_| {})),
        ("run-b/summary.json".into(), summary(environment, "run-b", |_| {})),
        ("run-a/report.preserves".into(), vec![0xb4, 0xb3, 0x01]),
        ("run-b/history.json".into(), br#"{"events":[]}"#.to_vec()),
    ]);
    let input = serde_json::json!({
        "schema": super::bundle::INPUT_SCHEMA, "class": "crash-and-restart", "environment": environment,
        "aspen_rev": REV, "binding_ref": format!("blake3:{}", "b".repeat(64)),
        "entries": [
            {"run_id": "run-b", "artifacts": [
                {"role": "summary", "path": "run-b/summary.json"}, {"role": "history", "path": "run-b/history.json"},
            ]},
            {"run_id": "run-a", "artifacts": [
                {"role": "summary", "path": "run-a/summary.json"}, {"role": "report", "path": "run-a/report.preserves"},
            ]},
        ],
    });
    (serde_json::from_value(input).expect("fixture input"), files)
}

fn assemble(input: &super::bundle::Input, files: &Files) -> Result<super::bundle::Assembled, super::bundle::Issue> {
    super::bundle::assemble(input, &mut |path: &str| files.get(path).cloned().ok_or(super::bundle::Issue::Read))
}

fn verify(bundle: &super::bundle::Digested, files: &Files) -> Result<String, super::bundle::Issue> {
    super::bundle::verify(bundle, &mut |path: &str| files.get(path).cloned().ok_or(super::bundle::Issue::Read))
}

fn outcome(
    edit: impl FnOnce(&mut super::bundle::Input, &mut Files),
) -> Result<super::bundle::Assembled, super::bundle::Issue> {
    let (mut input, mut files) = fixture(ENV);
    edit(&mut input, &mut files);
    assemble(&input, &files)
}

fn denied(edit: impl FnOnce(&mut super::bundle::Input, &mut Files)) -> super::bundle::Issue {
    outcome(edit).expect_err("bundle refused")
}

/// `count` runs or artifacts of plain bytes, so bounds are exercised without campaign summaries.
fn plain(files: &mut Files, prefix: &str, count: usize) -> Vec<String> {
    let paths: Vec<String> = (0..count).map(|index| format!("{prefix}/{index:03}.bin")).collect();
    paths.iter().for_each(|path| drop(files.insert(path.clone(), path.clone().into_bytes())));
    paths
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn assembled_bundle_is_sorted_digested_and_bound_to_canonical_preserves() {
    let (input, files) = fixture(ENV);
    let assembled = assemble(&input, &files).expect("admitted bundle");
    let bundle = &assembled.bundle;
    assert_eq!(bundle.schema, super::bundle::SCHEMA);
    let runs: Vec<&str> = bundle.entries.iter().map(|entry| entry.run_id.as_str()).collect();
    assert_eq!(runs, ["run-a", "run-b"]);
    let roles: Vec<&str> = bundle.entries[0].artifacts.iter().map(|artifact| artifact.role.as_str()).collect();
    assert_eq!(roles, ["report", "summary"]);
    let report = &bundle.entries[0].artifacts[0];
    assert_eq!(report.blake3, format!("blake3:{}", blake3::hash(&files["run-a/report.preserves"]).to_hex()));
    let canonical = crate::live_reliability::profile::canonical_ref(bundle).expect("canonical ref");
    assert_eq!(assembled.evidence_ref, canonical);
    let rendered = serde_json::to_vec(bundle).expect("rendered json");
    assert_ne!(assembled.evidence_ref, format!("blake3:{}", blake3::hash(&rendered).to_hex()));
    assert_eq!(verify(bundle, &files), Ok(canonical));
    let mut reordered = input.clone();
    reordered.entries.reverse();
    reordered.entries.iter_mut().for_each(|entry| entry.artifacts.reverse());
    assert_eq!(assemble(&reordered, &files).expect("reordered input").evidence_ref, assembled.evidence_ref);
}

#[test]
fn input_schema_and_unknown_fields_are_refused() {
    let (input, _) = fixture(ENV);
    let mut value = serde_json::to_value(&input).expect("input json");
    assert_eq!(serde_json::from_value::<super::bundle::Input>(value.clone()).ok(), Some(input.clone()));
    value["production_admission"] = "admitted".into();
    assert!(serde_json::from_value::<super::bundle::Input>(value).is_err());
    assert_eq!(denied(|input, _| input.schema = super::bundle::SCHEMA.into()), super::bundle::Issue::Schema);
}

#[test]
fn class_must_be_a_production_evidence_class() {
    for class in PRODUCTION_EVIDENCE_CLASSES {
        assert!(outcome(|input, _| input.class = class.into()).is_ok(), "{class}");
    }
    assert_eq!(denied(|input, _| input.class = "dashboard-uptime".into()), super::bundle::Issue::Class);
}

#[test]
fn environment_is_a_bounded_stable_non_reserved_id() {
    for environment in ["a", ENV, "e".repeat(128).as_str()] {
        let (input, files) = fixture(environment);
        assert!(assemble(&input, &files).is_ok(), "{environment}");
    }
    let reserved = ["", "production", "model", "Lan", "lan_3", "lan 3"];
    for environment in reserved.into_iter().chain(["e".repeat(129).as_str()]) {
        let (input, files) = fixture(environment);
        assert_eq!(assemble(&input, &files).err(), Some(super::bundle::Issue::Environment), "{environment:?}");
    }
}

#[test]
fn revision_and_binding_ref_are_exact_digests() {
    assert!(outcome(|input, _| input.binding_ref = format!("blake3:{}", "0".repeat(64))).is_ok());
    let (upper, letter) = (REV.to_uppercase(), format!("{}g", &REV[1..]));
    for revision in [&REV[1..], upper.as_str(), letter.as_str()] {
        assert_eq!(denied(|input, _| input.aspen_rev = revision.into()), super::bundle::Issue::AspenRev);
    }
    let digest = |digit: &str, count: usize| format!("blake3:{}", digit.repeat(count));
    let bindings = ["b".repeat(64), digest("B", 64), digest("b", 63)];
    for binding in bindings {
        assert_eq!(denied(|input, _| input.binding_ref = binding), super::bundle::Issue::BindingRef);
    }
}

fn runs(input: &mut super::bundle::Input, files: &mut Files, count: usize) {
    input.entries = plain(files, "runs", count)
        .into_iter()
        .enumerate()
        .map(|(index, path)| super::bundle::Run {
            run_id: format!("run-{index:03}"),
            artifacts: vec![locator("data", &path)],
        })
        .collect();
}

#[test]
fn entries_are_non_empty_bounded_and_unique() {
    assert!(outcome(|input, files| runs(input, files, super::bundle::MAX_ENTRIES)).is_ok());
    assert_eq!(
        denied(|input, files| runs(input, files, super::bundle::MAX_ENTRIES + 1)),
        super::bundle::Issue::Entries
    );
    assert_eq!(denied(|input, _| input.entries.clear()), super::bundle::Issue::Entries);
    let duplicate = |input: &mut super::bundle::Input, files: &mut Files| {
        runs(input, files, 2);
        input.entries[1].run_id = input.entries[0].run_id.clone();
    };
    assert_eq!(denied(duplicate), super::bundle::Issue::DuplicateRun);
}

#[test]
fn run_ids_and_roles_are_bounded_names() {
    let long = "r".repeat(super::bundle::MAX_NAME_BYTES);
    assert!(outcome(|input, _| input.entries[1].artifacts[1].role = long.clone()).is_ok());
    let unsummarized = |input: &mut super::bundle::Input, files: &mut Files| {
        runs(input, files, 1);
        input.entries[0].run_id = long.clone();
    };
    assert!(outcome(unsummarized).is_ok());
    for name in ["", "run/a", "run a", format!("{long}r").as_str()] {
        assert_eq!(denied(|input, _| input.entries[1].artifacts[1].role = name.into()), super::bundle::Issue::Role);
        assert_eq!(denied(|input, _| input.entries[1].run_id = name.into()), super::bundle::Issue::RunId);
    }
}

#[test]
fn artifacts_are_non_empty_bounded_and_unique_by_role_and_path() {
    let fill = |count: usize| {
        move |input: &mut super::bundle::Input, files: &mut Files| {
            input.entries[1].artifacts = plain(files, "bulk", count).iter().map(|path| locator("data", path)).collect();
        }
    };
    assert!(outcome(fill(super::bundle::MAX_ARTIFACTS)).is_ok());
    assert_eq!(denied(fill(super::bundle::MAX_ARTIFACTS + 1)), super::bundle::Issue::Artifacts);
    assert_eq!(denied(|input, _| input.entries[0].artifacts.clear()), super::bundle::Issue::Artifacts);
    let shared_path = |input: &mut super::bundle::Input, _: &mut Files| {
        input.entries[0].artifacts.push(locator("copy", "run-b/history.json"))
    };
    assert!(outcome(shared_path).is_ok());
    let repeated = |input: &mut super::bundle::Input, _: &mut Files| {
        input.entries[0].artifacts.push(locator("history", "run-b/history.json"))
    };
    assert_eq!(denied(repeated), super::bundle::Issue::DuplicateArtifact);
}

#[test]
fn paths_are_relative_normalized_and_bounded() {
    let longest = "p".repeat(super::bundle::MAX_PATH_BYTES);
    for path in ["a", "a/b.c/d", "...", ".hidden/x", longest.as_str()] {
        assert!(super::bundle::path_admitted(path), "{path}");
    }
    let too_long = format!("{longest}p");
    let absolute = ["", "/etc/passwd", "../x", "a/../b", "a/./b"];
    let malformed = ["./a", "a//b", "a/", "a\\b", "a\nb", too_long.as_str()];
    for path in absolute.into_iter().chain(malformed) {
        assert!(!super::bundle::path_admitted(path), "{path:?}");
    }
    let escaping = |input: &mut super::bundle::Input, files: &mut Files| {
        files.insert("../outside.json".into(), b"{}".to_vec());
        input.entries[0].artifacts[0].path = "../outside.json".into();
    };
    assert_eq!(denied(escaping), super::bundle::Issue::Path);
}

#[test]
fn artifact_bytes_are_bounded_and_read_failures_propagate() {
    assert!(super::bundle::artifact_len_admitted(super::bundle::MAX_ARTIFACT_BYTES));
    assert!(!super::bundle::artifact_len_admitted(super::bundle::MAX_ARTIFACT_BYTES + 1));
    assert_eq!(denied(|_, files| drop(files.remove("run-b/history.json"))), super::bundle::Issue::Read);
}

fn planted(run: &str, edit: impl FnOnce(&mut serde_json::Value)) -> super::bundle::Issue {
    let bytes = summary(ENV, run, edit);
    denied(|_, files| drop(files.insert("run-a/summary.json".into(), bytes)))
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn run_summaries_must_be_real_denied_and_match_the_bundle() {
    let cases: [(SummaryEdit, super::bundle::Issue); 4] = [
        (|value| value["mode"] = "dry-run".into(), super::bundle::Issue::SummaryMode),
        (|value| value["production_admission"] = "admitted".into(), super::bundle::Issue::SummaryAdmission),
        (|value| value["aspen_rev"] = "f".repeat(40).into(), super::bundle::Issue::SummaryRev),
        (|value| value["environment"] = "other-lan".into(), super::bundle::Issue::SummaryEnvironment),
    ];
    for (edit, issue) in cases {
        assert_eq!(planted("run-a", edit), issue);
    }
    assert_eq!(planted("run-b", |_| {}), super::bundle::Issue::SummaryRun);
    let incomplete = |value: &mut serde_json::Value| drop(value.as_object_mut().map(|object| object.remove("mode")));
    assert_eq!(planted("run-a", incomplete), super::bundle::Issue::Summary);
    let foreign = summary(ENV, "run-x", |value| {
        value["schema"] = "molten.other-report.v1".into();
        value["mode"] = "dry-run".into();
    });
    assert!(outcome(|_, files| drop(files.insert("run-a/summary.json".into(), foreign))).is_ok());
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn verify_recomputes_digests_requires_canonical_order_and_revalidates() {
    let (input, mut files) = fixture(ENV);
    let bundle = assemble(&input, &files).expect("admitted bundle").bundle;
    let changed = |edit: fn(&mut super::bundle::Digested)| {
        let mut copy = bundle.clone();
        edit(&mut copy);
        copy
    };
    let wrong_schema = changed(|copy| copy.schema = super::bundle::INPUT_SCHEMA.into());
    assert_eq!(verify(&wrong_schema, &files), Err(super::bundle::Issue::Schema));
    assert_eq!(verify(&changed(|copy| copy.entries.reverse()), &files), Err(super::bundle::Issue::Order));
    let reordered = changed(|copy| copy.entries[0].artifacts.reverse());
    assert_eq!(verify(&reordered, &files), Err(super::bundle::Issue::Order));
    let duplicated = changed(|copy| copy.entries[1] = copy.entries[0].clone());
    assert_eq!(verify(&duplicated, &files), Err(super::bundle::Issue::DuplicateRun));
    let forged = changed(|copy| copy.entries[0].artifacts[0].blake3 = format!("blake3:{}", "0".repeat(64)));
    assert_eq!(verify(&forged, &files), Err(super::bundle::Issue::Digest));
    assert_eq!(verify(&changed(|copy| copy.class = "uptime".into()), &files), Err(super::bundle::Issue::Class));
    files.insert("run-a/summary.json".into(), summary(ENV, "run-a", |value| value["mode"] = "dry-run".into()));
    assert_eq!(verify(&bundle, &files), Err(super::bundle::Issue::SummaryMode));
    files.insert("run-a/summary.json".into(), summary(ENV, "run-a", |_| {}));
    files.insert("run-b/history.json".into(), b"{}".to_vec());
    assert_eq!(verify(&bundle, &files), Err(super::bundle::Issue::Digest));
}

#[test]
fn issue_names_are_stable_and_distinct() {
    let issues = [
        super::bundle::Issue::Schema,
        super::bundle::Issue::Order,
        super::bundle::Issue::Path,
        super::bundle::Issue::Read,
    ];
    let names: std::collections::BTreeSet<&str> = issues.iter().map(|issue| issue.as_str()).collect();
    assert_eq!(names.len(), issues.len());
    assert_eq!(super::bundle::Issue::SummaryAdmission.to_string(), "summary-admission");
}
