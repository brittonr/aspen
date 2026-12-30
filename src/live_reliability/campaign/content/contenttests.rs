//! Bundle content verification over retained-run fixtures: every run kind is admitted for the
//! classes the table names and refused for the rest, and every way a run's content fails to prove
//! a bounded-valid campaign on the bundle's environment and binding is refused.

type Issue = super::super::bundle::Issue;
type RunKind = super::super::classes::RunKind;
type Files = super::super::content::contentfixtures::Files;
type Site = super::super::content::contentfixtures::Site;
type Scenario = crate::live_reliability::intake::fixture::Scenario;
type Edit = fn(&mut Files);
/// A class and the workload scenario a run of it re-imports.
type WorkloadCase = (&'static str, fn() -> Scenario);
/// A class and the non-workload run that evidences it.
type TranscriptCase = (&'static str, fn(&str, &Site) -> Files);
/// An edit to a retained soak and the issue it must be refused with.
type SoakCase = (fn(&mut serde_json::Value), Issue);

/// The outcome of a `class` bundle of one run, `run`.
fn judged(class: &str, site: &Site, run: Files) -> Result<String, Issue> {
    let (input, files) = super::super::content::contentfixtures::bundled(class, site, vec![("run-a", run)]);
    super::super::content::contentfixtures::assemble(&input, &files).map(|assembled| assembled.evidence_ref)
}

fn restart() -> Files {
    super::super::content::contentfixtures::workload(Scenario::restart(), "run-a", &Site::fixture())
}

fn transcript(make: fn(&str, &Site) -> Files) -> Files {
    make("run-a", &Site::fixture())
}

fn edited(mut files: Files, path: &str, change: impl FnOnce(&mut serde_json::Value)) -> Files {
    super::super::content::contentfixtures::edit(&mut files, path, change);
    files
}

// r[verify molten.fabric_consistency.production_evidence_classes]
#[test]
fn every_production_class_admits_a_kind_a_cohort_run_produces() {
    let classes = super::super::classes::CLASS_RUN_KINDS.map(|(class, _)| class);
    assert_eq!(classes, molten_coordination_core::roster::PRODUCTION_EVIDENCE_CLASSES);
    for (class, kinds) in super::super::classes::CLASS_RUN_KINDS {
        assert!(!kinds.is_empty(), "{class}");
    }
    assert!(super::super::classes::admissible("dashboard-uptime").is_empty());
    let restart = |snapshot_catch_up| crate::live_reliability::fault::Mechanism::ProcessRestart {
        endpoint: "192.168.1.1:7500".into(),
        down_ms: 500,
        snapshot_catch_up,
    };
    assert_eq!(RunKind::of_mechanism(&restart(true)), RunKind::SnapshotCatchUp);
    assert_eq!(RunKind::of_mechanism(&restart(false)), RunKind::ProcessRestart);
    assert_eq!(super::super::classes::admissible("snapshot-catch-up"), [RunKind::SnapshotCatchUp]);
    assert_eq!(RunKind::SnapshotCatchUp.as_str(), "snapshot-catch-up-restart");
}

// r[verify molten.fabric_consistency.production_evidence_content]
// r[verify molten.fabric_consistency.production_evidence_classes]
#[test]
fn workload_runs_reimport_as_bounded_valid_evidence_of_their_classes() {
    let cases: [WorkloadCase; 6] = [
        ("crash-and-restart", Scenario::restart),
        ("single-member-disk-loss", Scenario::disk_loss),
        ("commit", Scenario::no_fault),
        ("admitted-live-transport", Scenario::partition),
        ("quorum-formation-and-loss", Scenario::majority_stop),
        ("durable-recovery", Scenario::vm_power_loss),
    ];
    for (class, scenario) in cases {
        let run = super::super::content::contentfixtures::workload(scenario(), "run-a", &Site::fixture());
        assert!(judged(class, &Site::fixture(), run).is_ok(), "{class}");
    }
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn non_workload_runs_rejudge_their_transcripts_and_soak() {
    let cases: [TranscriptCase; 4] = [
        ("stale-epoch-fencing", super::super::content::contentfixtures::replay),
        ("placement-and-membership", super::super::content::contentfixtures::membership),
        ("operator-recovery", super::super::content::contentfixtures::runbook),
        ("bounded-resources", super::super::content::contentfixtures::soak),
    ];
    for (class, make) in cases {
        assert!(judged(class, &Site::fixture(), transcript(make)).is_ok(), "{class}");
    }
}

// r[verify molten.fabric_consistency.production_evidence_classes]
#[test]
fn a_valid_run_of_a_kind_its_class_does_not_admit_is_refused() {
    let site = Site::fixture();
    let disk_loss = super::super::content::contentfixtures::workload(Scenario::disk_loss(), "run-a", &site);
    assert_eq!(judged("durable-recovery", &site, restart()), Err(Issue::RunKind));
    assert_eq!(judged("crash-and-restart", &site, disk_loss), Err(Issue::RunKind));
    let replay = transcript(super::super::content::contentfixtures::replay);
    assert_eq!(judged("placement-and-membership", &site, replay), Err(Issue::RunKind));
    let soak = transcript(super::super::content::contentfixtures::soak);
    assert_eq!(judged("operator-recovery", &site, soak), Err(Issue::RunKind));
    let no_fault = super::super::content::contentfixtures::workload(Scenario::no_fault(), "run-a", &site);
    assert_eq!(judged("separate-durable-namespaces", &site, no_fault), Err(Issue::RunKind));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn metadata_only_and_summary_less_runs_are_refused() {
    let site = Site::fixture();
    let metadata_only = |files: Files| files.into_iter().filter(|(path, _)| path == "summary.json").collect::<Files>();
    assert_eq!(judged("crash-and-restart", &site, metadata_only(restart())), Err(Issue::RunContent));
    let replay = metadata_only(transcript(super::super::content::contentfixtures::replay));
    assert_eq!(judged("stale-epoch-fencing", &site, replay), Err(Issue::RunContent));
    let mut summary_less = restart();
    summary_less.remove("summary.json");
    assert_eq!(judged("crash-and-restart", &site, summary_less), Err(Issue::NoSummary));
    let foreign = edited(restart(), "summary.json", |summary| summary["schema"] = "molten.other-report.v1".into());
    assert_eq!(judged("crash-and-restart", &site, foreign), Err(Issue::NoSummary));
    let incomplete =
        edited(restart(), "summary.json", |summary| summary["classification"] = "bounded-live-incomplete".into());
    assert_eq!(judged("crash-and-restart", &site, incomplete), Err(Issue::SummaryClassification));
    let unknown = edited(restart(), "summary.json", |summary| summary["scenario"] = "leader-kill".into());
    assert_eq!(judged("crash-and-restart", &site, unknown), Err(Issue::SummaryScenario));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn a_workload_run_on_another_binding_or_environment_is_refused() {
    let upgraded = Site::on(&crate::codec::content_ref_from_bytes(b"upgraded binding.json"));
    let run = || super::super::content::contentfixtures::workload(Scenario::restart(), "run-a", &upgraded);
    assert!(judged("crash-and-restart", &upgraded, run()).is_ok(), "a run on its own binding");
    let fixture = Site::fixture();
    let claimed =
        edited(run(), "summary.json", |summary| summary["source_binding_ref"] = fixture.binding.clone().into());
    assert_eq!(judged("crash-and-restart", &fixture, claimed), Err(Issue::RunBinding));
    // A self-consistent run in another environment, whose summary claims the bundle's.
    let another_lan = Site {
        environment: "another-lan".into(),
        binding: fixture.binding.clone(),
    };
    let elsewhere = super::super::content::contentfixtures::workload(Scenario::restart(), "run-a", &another_lan);
    let elsewhere =
        edited(elsewhere, "summary.json", |summary| summary["environment"] = fixture.environment.clone().into());
    assert_eq!(judged("crash-and-restart", &fixture, elsewhere), Err(Issue::RunEnvironment));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn a_run_whose_payload_names_another_run_is_refused() {
    let fixture = Site::fixture();
    let other_run = super::super::content::contentfixtures::workload(Scenario::restart(), "run-b", &fixture);
    let other_run = edited(other_run, "summary.json", |summary| summary["run_id"] = "run-a".into());
    assert_eq!(judged("crash-and-restart", &fixture, other_run), Err(Issue::RunIdentity));
    let replay =
        edited(transcript(super::super::content::contentfixtures::replay), "replay-transcript.json", |transcript| {
            transcript["run_id"] = "run-b".into();
        });
    assert_eq!(judged("stale-epoch-fencing", &fixture, replay), Err(Issue::RunIdentity));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn a_workload_run_whose_intake_or_import_does_not_hold_is_refused() {
    let site = Site::fixture();
    let report = "live-reliability/report-chaoscontrol-native.json";
    let cases: [(Edit, Issue); 5] = [
        (|files| drop(files.remove("live-reliability/readiness/node-b.json")), Issue::Intake),
        (|files| drop(files.remove("import-inputs/fault.json")), Issue::RunContent),
        (|files| drop(files.insert("import-inputs/checker.json".into(), b"{}".to_vec())), Issue::RunMalformed),
        (|files| drop(files.remove("live-reliability/history.json")), Issue::RunContent),
        (
            |files| {
                let path = "live-reliability/report-chaoscontrol-native.json";
                super::super::content::contentfixtures::edit(files, path, |report| {
                    report["history_id"] = format!("blake3:{}", "0".repeat(64)).into()
                });
            },
            Issue::Import,
        ),
    ];
    for (change, issue) in cases {
        let mut run = restart();
        change(&mut run);
        assert_eq!(judged("crash-and-restart", &site, run), Err(issue), "{issue}");
    }
    let unknown = edited(restart(), report, |report| {
        report["verdict"] = "unknown".into();
        report["unknown"] = serde_json::json!({"reason":"checker-bound"});
    });
    assert_eq!(judged("crash-and-restart", &site, unknown), Err(Issue::NotBoundedValid));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn transcripts_that_do_not_validate_are_refused() {
    let site = Site::fixture();
    let replay = transcript(super::super::content::contentfixtures::replay);
    let accepted = edited(replay.clone(), "replay-transcript.json", |transcript| {
        transcript["steps"][7]["response"]["outcome"] = "ok".into();
        transcript["steps"][7]["response"]["pre_effect_denial"] = false.into();
    });
    assert_eq!(judged("stale-epoch-fencing", &site, accepted), Err(Issue::Transcript));
    let partial = edited(replay, "replay-transcript.json", |transcript| {
        let reads = transcript["after"]["reads"].as_array_mut().expect("cohort reads");
        reads.pop();
    });
    assert_eq!(judged("stale-epoch-fencing", &site, partial), Err(Issue::Transcript));
    let membership = edited(
        transcript(super::super::content::contentfixtures::membership),
        "membership-transcript.json",
        |transcript| {
            transcript["probes"][0]["exit"] = 0.into();
        },
    );
    assert_eq!(judged("placement-and-membership", &site, membership), Err(Issue::Transcript));
    let runbook = edited(
        transcript(super::super::content::contentfixtures::runbook),
        "runbook-transcript.json",
        |transcript| {
            transcript["steps"][2]["executed"][1]["exit"] = 1.into();
        },
    );
    assert_eq!(judged("operator-recovery", &site, runbook), Err(Issue::Transcript));
}

// r[verify molten.fabric_consistency.production_evidence_content]
#[test]
fn a_soak_is_rejudged_against_its_declared_bounds() {
    let site = Site::fixture();
    let soak = || transcript(super::super::content::contentfixtures::soak);
    let cases: [SoakCase; 4] = [
        (|soak| soak["report"]["hosts"][0]["max_fds"] = 3.into(), Issue::Soak),
        (|soak| soak["samples"][4]["fds"] = 9_000.into(), Issue::Soak),
        (|soak| soak["issue"] = "gap".into(), Issue::Soak),
        (|soak| soak["schema"] = "molten.other-soak.v1".into(), Issue::RunMalformed),
    ];
    for (change, issue) in cases {
        assert_eq!(judged("bounded-resources", &site, edited(soak(), "soak.json", change)), Err(issue), "{issue}");
    }
    let single = edited(soak(), "soak.json", |soak| {
        let samples = soak["samples"].as_array().cloned().unwrap_or_default();
        let kept: Vec<_> = samples.into_iter().filter(|sample| sample["host"] == "node-a").collect();
        let declared: crate::live_reliability::campaign::soak::Declared = serde_json::from_value(serde_json::json!({
            "hosts":["node-a"],"duration_ms":2_000,"interval_ms":1_000,"max_gap_ms":1_500,"redb_max_bytes":1_048_576,
        }))
        .expect("declared");
        let typed: Vec<_> = kept.iter().map(|sample| serde_json::from_value(sample.clone()).expect("sample")).collect();
        let report = crate::live_reliability::campaign::soak::evaluate(&declared, &typed).expect("one-host soak");
        soak["samples"] = kept.into();
        soak["report"] = serde_json::to_value(report).expect("report");
    });
    assert_eq!(judged("bounded-resources", &site, single), Err(Issue::Soak));
}

/// `tests/fixtures/production-evidence` holds exactly the generated runs and the cohort's
/// declaration, byte for byte. With `MOLTEN_BLESS_PRODUCTION_EVIDENCE=1` the test writes them.
#[test]
fn committed_cli_fixtures_are_the_generated_runs() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(super::super::content::contentfixtures::COMMITTED);
    let is_blessing = std::env::var_os("MOLTEN_BLESS_PRODUCTION_EVIDENCE").is_some();
    let (name, declaration) = super::super::admission::contentselections::committed_declaration();
    if is_blessing {
        write_run(&root, &Files::from([(name.to_owned(), declaration.clone())]));
    }
    assert_eq!(std::fs::read(root.join(name)).expect("committed declaration"), declaration);
    for (run_id, files) in super::super::content::contentfixtures::committed() {
        let run = root.join(run_id);
        if is_blessing {
            write_run(&run, &files);
        }
        for (path, bytes) in &files {
            let file = run.join(path);
            assert_eq!(&std::fs::read(&file).expect("committed fixture"), bytes, "{}", file.display());
        }
        assert_eq!(walk(&run), files.keys().cloned().collect::<std::collections::BTreeSet<_>>(), "{run_id}");
    }
}
fn write_run(run: &std::path::Path, files: &Files) {
    for (path, bytes) in files {
        let file = run.join(path);
        std::fs::create_dir_all(file.parent().expect("run directory")).expect("fixture directory");
        std::fs::write(&file, bytes).expect("write fixture");
    }
}

/// Every regular file beneath `run`, by its path relative to it; at most a bundle run's artifacts.
fn walk(run: &std::path::Path) -> std::collections::BTreeSet<String> {
    let mut found = std::collections::BTreeSet::new();
    let mut pending = vec![run.to_path_buf()];
    while let Some(directory) = pending.pop() {
        assert!(found.len() + pending.len() <= super::super::bundle::MAX_ARTIFACTS, "fixture run exceeds its bound");
        for entry in std::fs::read_dir(&directory).expect("fixture directory") {
            let path = entry.expect("fixture entry").path();
            if path.is_dir() {
                pending.push(path);
            } else {
                found.insert(path.strip_prefix(run).expect("beneath the run").to_string_lossy().into_owned());
            }
        }
    }
    found
}
