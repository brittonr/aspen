//! Minimal cases derived from the real fixture under the test campaign key: a snapshot-backed
//! replay of it, and the fsync-lie shape in which the restarted participant re-exports both
//! commands (the retained `z1-lie` and Q2 negatives). Real replay and failing bundles are imported
//! from the retained campaigns; their members are too large to commit.

type ExpectedReplay = super::super::ExpectedReplay;
type ImportIssue = super::super::ImportIssue;
type Forger = super::forge::Forger;

const ORIGINAL: &str = "blake3:8690bb3876018c59a220599b38e8244c824fe1753cd753435da310b72642b39e";

fn replayed(class: &str, original_outcome: serde_json::Value) -> Forger {
    let mut forge = Forger::new();
    forge.member("run-config", |config| {
        config["origin"] = "setup-snapshot".into();
        config["replay_of"] = ORIGINAL.into();
    });
    forge.expected(|expected| {
        expected.replay = ExpectedReplay::SnapshotBacked {
            original_execution_ref: ORIGINAL.into(),
            replay_class: super::super::replay::REPRODUCED.into(),
        };
    });
    let config: serde_json::Value = serde_json::from_str(&forge.inputs.members["run-config"]).unwrap();
    let outcome = serde_json::json!({"verdict": {"verdict": "pass", "violations": []}});
    let verdict = serde_json::json!({
        "schema": super::super::REPLAY_VERDICT_SCHEMA,
        "comparison": {"first_divergence": null, "observations_compared": 6, "replay_class": class,
            "scheduler_refs_equal": false},
        "non_claims": super::super::REPLAY_NON_CLAIMS,
        "original_execution_ref": ORIGINAL, "original_outcome": original_outcome,
        "replay_execution_ref": forge.bundle_value().execution_ref, "replay_outcome": outcome,
        "setup_snapshot": config["setup_snapshot"],
    });
    forge.inputs.replay_verdict = Some(verdict.to_string());
    forge
}

#[test]
fn reproduced_snapshot_replay_imports_with_its_replay_class() {
    let outcome = serde_json::json!({"verdict": {"verdict": "pass", "violations": []}});
    let imported = replayed(super::super::replay::REPRODUCED, outcome).import().expect("replay");
    assert_eq!(imported.replay_class, super::super::replay::REPRODUCED);
}

#[test]
fn replay_class_or_outcome_that_disagrees_with_the_expectation_is_denied() {
    let outcome = serde_json::json!({"verdict": {"verdict": "pass", "violations": []}});
    let forge = replayed("snapshot_backed_not_reproduced", outcome);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
    let failed = serde_json::json!({"verdict": {"verdict": "fail", "violations": []}});
    let forge = replayed(super::super::replay::REPRODUCED, failed);
    assert_eq!(forge.import().unwrap_err(), ImportIssue::Replay);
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
