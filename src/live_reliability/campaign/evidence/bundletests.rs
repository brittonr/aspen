//! Evidence bundle assembly and verification over retained-run fixtures; every structural
//! validation has an admitted and a refused case. A bound or name that is admitted but whose run
//! holds no campaign content is refused only for its content (`contenttests` covers content).

type Issue = super::super::bundle::Issue;
type Files = super::super::content::contentfixtures::Files;
type Site = super::super::content::contentfixtures::Site;

type Scenario = crate::live_reliability::intake::fixture::Scenario;
type SummaryEdit = fn(&mut serde_json::Value);

/// Two process-restart runs listed out of canonical order, as a `crash-and-restart` bundle.
fn fixture_on(site: &Site) -> (super::super::bundle::Input, Files) {
    let restart = |run_id: &'static str| {
        (run_id, super::super::content::contentfixtures::workload(Scenario::restart(), run_id, site))
    };
    super::super::content::contentfixtures::bundled("crash-and-restart", site, vec![restart("run-b"), restart("run-a")])
}

fn fixture() -> (super::super::bundle::Input, Files) {
    fixture_on(&Site::fixture())
}

fn locator(role: crate::codec::FieldLabel<'_>, path: &str) -> super::super::bundle::Locator {
    super::super::bundle::Locator {
        role: role.0.into(),
        path: path.into(),
    }
}

fn assemble(input: &super::super::bundle::Input, files: &Files) -> Result<super::super::bundle::Assembled, Issue> {
    super::super::content::contentfixtures::assemble(input, files)
}

fn verify(bundle: &super::super::bundle::Digested, files: &Files) -> Result<String, Issue> {
    let declaration = super::super::admission::contentselections::declaration(&bundle.environment);
    super::super::bundle::verify(bundle, &declaration, &mut |path: &str| files.get(path).cloned().ok_or(Issue::Read))
}

fn outcome(
    edit: impl FnOnce(&mut super::super::bundle::Input, &mut Files),
) -> Result<super::super::bundle::Assembled, Issue> {
    let (mut input, mut files) = fixture();
    edit(&mut input, &mut files);
    assemble(&input, &files)
}

fn denied(edit: impl FnOnce(&mut super::super::bundle::Input, &mut Files)) -> Issue {
    outcome(edit).expect_err("bundle refused")
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn assembled_bundle_is_sorted_digested_and_bound_to_canonical_preserves() {
    let (input, files) = fixture();
    let assembled = assemble(&input, &files).expect("admitted bundle");
    let bundle = &assembled.bundle;
    assert_eq!(bundle.schema, super::super::bundle::SCHEMA);
    let runs: Vec<&str> = bundle.entries.iter().map(|entry| entry.run_id.as_str()).collect();
    assert_eq!(runs, ["run-a", "run-b"]);
    let keys: Vec<(&str, &str)> = bundle.entries[0]
        .artifacts
        .iter()
        .map(|artifact| (artifact.role.as_str(), artifact.path.as_str()))
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(keys, sorted);
    let summary = bundle.entries[0]
        .artifacts
        .iter()
        .find(|artifact| artifact.role == "summary.json")
        .expect("summary");
    assert_eq!(summary.digest_ref, format!("blake3:{}", blake3::hash(&files["run-a/summary.json"]).to_hex()));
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
    let (input, _) = fixture();
    let mut value = serde_json::to_value(&input).expect("input json");
    assert_eq!(serde_json::from_value::<super::super::bundle::Input>(value.clone()).ok(), Some(input.clone()));
    value["production_admission"] = "admitted".into();
    assert!(serde_json::from_value::<super::super::bundle::Input>(value).is_err());
    assert_eq!(denied(|input, _| input.schema = super::super::bundle::SCHEMA.into()), Issue::Schema);
}

#[test]
fn class_must_be_a_production_evidence_class() {
    for class in ["crash-and-restart", "elections"] {
        assert!(outcome(|input, _| input.class = class.into()).is_ok(), "{class}");
    }
    for class in molten_coordination_core::roster::PRODUCTION_EVIDENCE_CLASSES {
        assert_ne!(outcome(|input, _| input.class = class.into()).err(), Some(Issue::Class), "{class}");
    }
    assert_eq!(denied(|input, _| input.class = "dashboard-uptime".into()), Issue::Class);
}

#[test]
fn environment_is_a_bounded_stable_non_reserved_id() {
    let binding = Site::fixture().binding;
    let site = |environment: &str| Site {
        environment: environment.into(),
        binding: binding.clone(),
    };
    for environment in [
        "a",
        super::super::content::contentfixtures::ENVIRONMENT,
        "e".repeat(128).as_str(),
    ] {
        let (input, files) = fixture_on(&site(environment));
        assert!(assemble(&input, &files).is_ok(), "{environment}");
    }
    let reserved = ["", "production", "model", "Lan", "lan_3", "lan 3"];
    for environment in reserved.into_iter().chain(["e".repeat(129).as_str()]) {
        let (mut input, files) = fixture();
        input.environment = environment.into();
        assert_eq!(assemble(&input, &files).err(), Some(Issue::Environment), "{environment:?}");
    }
}

#[test]
fn revision_and_binding_ref_are_exact_digests() {
    let rev = super::super::content::contentfixtures::REV;
    let (upper, letter) = (rev.to_uppercase(), format!("{}g", &rev[1..]));
    for revision in [&rev[1..], upper.as_str(), letter.as_str()] {
        assert_eq!(denied(|input, _| input.aspen_rev = revision.into()), Issue::AspenRev);
    }
    let digest = |digit: &str, count: usize| format!("blake3:{}", digit.repeat(count));
    let bindings = ["b".repeat(64), digest("B", 64), digest("b", 63)];
    for binding in bindings {
        assert_eq!(denied(|input, _| input.binding_ref = binding), Issue::BindingRef);
    }
}

fn planted(run: &str, edit: impl FnOnce(&mut serde_json::Value)) -> Issue {
    let path = format!("{run}/summary.json");
    denied(|_, files| {
        let bytes = files[&path].clone();
        files.insert("run-a/summary.json".into(), bytes);
        super::super::content::contentfixtures::edit(files, "run-a/summary.json", edit);
    })
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
#[test]
fn run_summaries_must_be_real_denied_and_match_the_bundle() {
    let cases: [(SummaryEdit, Issue); 4] = [
        (|value| value["mode"] = "dry-run".into(), Issue::SummaryMode),
        (|value| value["production_admission"] = "admitted".into(), Issue::SummaryAdmission),
        (|value| value["aspen_rev"] = "f".repeat(40).into(), Issue::SummaryRev),
        (|value| value["environment"] = "other-lan".into(), Issue::SummaryEnvironment),
    ];
    for (edit, issue) in cases {
        assert_eq!(planted("run-a", edit), issue);
    }
    assert_eq!(planted("run-b", |_| {}), Issue::SummaryRun);
    let incomplete = |value: &mut serde_json::Value| drop(value.as_object_mut().map(|object| object.remove("mode")));
    assert_eq!(planted("run-a", incomplete), Issue::Summary);
    let foreign = |input: &mut super::super::bundle::Input, files: &mut Files| {
        let note = serde_json::json!({"schema":"molten.other-report.v1","run_id":"run-x","mode":"dry-run"});
        files.insert("run-a/notes.json".into(), serde_json::to_vec(&note).expect("note"));
        input.entries[1].artifacts.push(locator(crate::codec::FieldLabel("notes"), "run-a/notes.json"));
    };
    assert!(outcome(foreign).is_ok());
}

// r[verify molten.testing.live_reliability_campaign_non_claims]
// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn verify_recomputes_digests_requires_canonical_order_and_rejudges() {
    let (input, mut files) = fixture();
    let bundle = assemble(&input, &files).expect("admitted bundle").bundle;
    let changed = |edit: fn(&mut super::super::bundle::Digested)| {
        let mut copy = bundle.clone();
        edit(&mut copy);
        copy
    };
    let wrong_schema = changed(|copy| copy.schema = super::super::bundle::INPUT_SCHEMA.into());
    assert_eq!(verify(&wrong_schema, &files), Err(Issue::Schema));
    assert_eq!(verify(&changed(|copy| copy.entries.reverse()), &files), Err(Issue::Order));
    assert_eq!(verify(&changed(|copy| copy.entries[0].artifacts.reverse()), &files), Err(Issue::Order));
    assert_eq!(verify(&changed(|copy| copy.entries[1] = copy.entries[0].clone()), &files), Err(Issue::DuplicateRun));
    let forged = changed(|copy| copy.entries[0].artifacts[0].digest_ref = format!("blake3:{}", "0".repeat(64)));
    assert_eq!(verify(&forged, &files), Err(Issue::Digest));
    assert_eq!(verify(&changed(|copy| copy.class = "uptime".into()), &files), Err(Issue::Class));
    assert_eq!(verify(&changed(|copy| copy.class = "durable-recovery".into()), &files), Err(Issue::RunKind));
    let summary = files["run-a/summary.json"].clone();
    super::super::content::contentfixtures::edit(&mut files, "run-a/summary.json", |value| {
        value["mode"] = "dry-run".into()
    });
    assert_eq!(verify(&bundle, &files), Err(Issue::SummaryMode));
    files.insert("run-a/summary.json".into(), summary);
    // A tampered artifact, still well-formed content, is refused by its digest.
    files.get_mut("run-b/live-reliability/history.json").expect("history").push(b'\n');
    assert_eq!(verify(&bundle, &files), Err(Issue::Digest));
}

#[test]
fn issue_names_are_stable_and_distinct() {
    let issues = [
        Issue::Schema,
        Issue::Order,
        Issue::Path,
        Issue::Read,
        Issue::RunKind,
        Issue::NoSummary,
        Issue::Declaration,
        Issue::Selection,
        Issue::Cohort,
        Issue::ScenarioConflict,
        Issue::Readiness,
        Issue::RequestSignature,
        Issue::JudgedBytes,
    ];
    let names: std::collections::BTreeSet<&str> = issues.iter().map(|issue| issue.as_str()).collect();
    assert_eq!(names.len(), issues.len());
    assert_eq!(Issue::SummaryAdmission.to_string(), "summary-admission");
    assert_eq!(Issue::RunKind.to_string(), "run-kind-inadmissible");
    assert_eq!(Issue::RunContent.to_string(), "run-content-missing");
    assert_eq!(Issue::ScenarioConflict.to_string(), "run-scenario-conflict");
    assert_eq!(Issue::RequestSignature.to_string(), "run-request-signature");
}

#[path = "bundletests/limits.rs"]
mod limits;
