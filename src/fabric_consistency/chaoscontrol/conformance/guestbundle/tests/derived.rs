//! Minimal cases derived from the real fixture under the test campaign key: snapshot-backed
//! replays of it, and the fsync-lie shape in which the restarted participant re-exports both
//! commands (the retained `z1-lie` and Q2 negatives). Real replay and failing bundles are imported
//! from the retained campaigns; their members are too large to commit.

type ExpectedReplay = super::super::ExpectedReplay;
type ImportIssue = super::super::ImportIssue;
type Forger = super::forge::Forger;
type ReplayClass = super::super::ReplayClass;
/// One change to a producer replay verdict.
type VerdictEdit = Box<dyn FnOnce(&mut serde_json::Value)>;

const ORIGINAL: &str = "blake3:8690bb3876018c59a220599b38e8244c824fe1753cd753435da310b72642b39e";

/// `forge` re-signed as a replay of [`ORIGINAL`] whose producer verdict claims `class`. The
/// verdict starts as a coherent re-derivation of the signed run; `edit` then changes it.
fn replayed(mut forge: Forger, class: ReplayClass, edit: impl FnOnce(&mut serde_json::Value)) -> Forger {
    forge.member("run-config", |config| {
        config["origin"] = "setup-snapshot".into();
        config["replay_of"] = ORIGINAL.into();
    });
    forge.expected(|expected| {
        expected.replay = ExpectedReplay::SnapshotBacked {
            original_execution_ref: ORIGINAL.into(),
            replay_class: class,
        };
    });
    let config: serde_json::Value = serde_json::from_str(&forge.inputs.members["run-config"]).unwrap();
    let outcome = forge.signed_outcome();
    let mut verdict = serde_json::json!({
        "schema": super::super::REPLAY_VERDICT_SCHEMA,
        "comparison": {"first_divergence": null, "observations_compared": forge.signed_observations(),
            "replay_class": class, "scheduler_refs_equal": false},
        "non_claims": super::super::REPLAY_NON_CLAIMS,
        "original_execution_ref": ORIGINAL, "original_outcome": outcome,
        "replay_execution_ref": forge.bundle_value().execution_ref, "replay_outcome": outcome,
        "setup_snapshot": config["setup_snapshot"],
    });
    edit(&mut verdict);
    forge.inputs.replay_verdict = Some(verdict.to_string());
    forge
}

/// The re-export shape as the failing finding it is.
fn failing() -> Forger {
    let mut forge = re_exported();
    forge.bundle(|bundle| bundle.verdict = chaoscontrol_smr::SafetyVerdict::Fail);
    forge.expected(|expected| expected.verdict = chaoscontrol_smr::SafetyVerdict::Fail);
    forge
}

fn unchanged(_: &mut serde_json::Value) {}

// r[verify molten.testing.chaoscontrol_smr_evidence]
#[test]
fn reproduced_class_imports_only_over_a_failing_signed_replay() {
    let imported = replayed(failing(), ReplayClass::SnapshotBackedReproduced, unchanged).import().expect("replay");
    assert_eq!(imported.replay_class, "snapshot_backed_reproduced");
    assert_eq!(imported.status, "guest-execution-fail");
    let forge = replayed(Forger::new(), ReplayClass::SnapshotBackedReproduced, unchanged);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
}

#[test]
fn no_bug_found_imports_only_over_a_passing_signed_replay() {
    let imported = replayed(Forger::new(), ReplayClass::NoBugFound, unchanged).import().expect("replay");
    assert_eq!(imported.replay_class, "no_bug_found");
    let forge = replayed(failing(), ReplayClass::NoBugFound, unchanged);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
}

#[test]
fn reproduction_that_disagrees_with_the_signed_replay_is_denied() {
    let pass = serde_json::json!({"verdict": {"verdict": "pass", "violations": []}});
    let edits: [VerdictEdit; 4] = [
        Box::new(move |verdict| verdict["original_outcome"] = pass),
        Box::new(|verdict| verdict["comparison"]["observations_compared"] = 7.into()),
        Box::new(|verdict| verdict["comparison"]["first_divergence"] = "producer drains differ".into()),
        Box::new(|verdict| verdict["comparison"]["replay_class"] = "no_bug_found".into()),
    ];
    for edit in edits {
        let forge = replayed(failing(), ReplayClass::SnapshotBackedReproduced, edit);
        assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
    }
}

#[test]
fn non_reproduction_must_name_a_divergence_the_signed_replay_bears_out() {
    let count = |text: &'static str| {
        move |verdict: &mut serde_json::Value| verdict["comparison"]["first_divergence"] = text.into()
    };
    let class = ReplayClass::SnapshotBackedNotReproduced;
    let imported = replayed(failing(), class, count("observation count: retained 9 replayed 8")).import();
    assert_eq!(imported.expect("non-reproduction").replay_class, "snapshot_backed_not_reproduced");
    let outcome = |verdict: &mut serde_json::Value| {
        verdict["comparison"]["first_divergence"] = "outcome: retained Verdict replayed Verdict".into();
    };
    let edits: [VerdictEdit; 4] = [
        Box::new(unchanged),
        Box::new(count("observation count: retained 9 replayed 7")),
        Box::new(count("observation 8: guest 0 sequence 1 differs from replayed guest 0 sequence 1")),
        Box::new(outcome),
    ];
    for edit in edits {
        assert_eq!(replayed(failing(), class, edit).import().unwrap_err(), ImportIssue::Replay);
    }
}

#[test]
fn unknown_or_non_cohort_replay_class_is_denied() {
    let unknown = |verdict: &mut serde_json::Value| verdict["comparison"]["replay_class"] = "reproduced".into();
    let forge = replayed(failing(), ReplayClass::SnapshotBackedReproduced, unknown);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
    let forge = replayed(failing(), ReplayClass::ReplayError, unchanged);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
    let mut forge = replayed(failing(), ReplayClass::SnapshotBackedReproduced, unchanged);
    let mut expected: serde_json::Value = serde_json::from_str(&forge.inputs.expected).unwrap();
    expected["replay"]["replay_class"] = "reproduced".into();
    forge.inputs.expected = expected.to_string();
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Decode);
}

fn re_exported() -> Forger {
    let mut forge = Forger::new();
    forge.member("observations", |records| {
        let records = records.as_array_mut().unwrap();
        let again: Vec<serde_json::Value> = records[2..4]
            .iter()
            .map(|record| {
                let mut record = record.clone();
                let sequence = record["source_sequence"].as_u64().unwrap() + 2;
                let projection: Vec<u8> = serde_json::from_value(record["projection"].clone()).unwrap();
                let mut chain: chaoscontrol_smr::ChainObservation = serde_json::from_slice(&projection).unwrap();
                chain.event_sequence = sequence;
                let bytes = serde_json::to_vec(&chain).unwrap();
                record["source_sequence"] = sequence.into();
                record["projection_ref"] = chaoscontrol_smr::observation::projection_ref(&bytes).into();
                record["projection"] = serde_json::to_value(bytes).unwrap();
                record
            })
            .collect();
        records.splice(4..4, again);
    });
    forge.member("drains", |drains| drains[1]["last_sequence"] = 4.into());
    forge.member("run-config", |config| config["observations"] = 8.into());
    forge.rehistory();
    forge
}

// r[verify molten.consensus.chaoscontrol_safety]
#[test]
fn re_exported_commands_import_only_as_the_failing_verdict_both_oracles_reach() {
    let mut forge = re_exported();
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Verdict);
    forge.bundle(|bundle| bundle.verdict = chaoscontrol_smr::SafetyVerdict::Fail);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Verdict);
    forge.expected(|expected| expected.verdict = chaoscontrol_smr::SafetyVerdict::Fail);
    let imported = forge.import().expect("retained negative control");
    assert_eq!(imported.status, "guest-execution-fail");
    let receipt = crate::preserves_rail::to_text(&imported.value).unwrap();
    assert!(receipt.contains("stale-or-duplicate-apply"));
}
