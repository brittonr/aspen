//! A workload campaign's retained `live-reliability/` tree in the layout `reliability intake`
//! reads, followed (live runs only) by `intake` and `import` exactly as
//! `scripts/live-reliability-campaign.sh` runs them.

pub(super) fn workload(
    session: &molten::live_reliability::campaign::effects::Session<'_>,
    out: &std::path::Path,
    dry_run: bool,
) -> molten::failures::Result<super::Finished> {
    let outcome = molten::live_reliability::campaign::driver::workload(session)?;
    let tree = super::directory(&out.join("live-reliability"))?;
    retain(&tree, &outcome.campaign)?;
    let inputs = out.join("import-inputs");
    super::super::super::write(&inputs.join("fault.json"), &outcome.fault)?;
    let mut issues = outcome.issues.clone();
    let mut exit = serde_json::Map::new();
    if dry_run {
        exit.insert("intake".into(), "skipped-dry-run".into());
        exit.insert("import".into(), "skipped-dry-run".into());
    } else {
        let intake = super::super::super::intake::run(super::super::super::intake::Paths {
            campaign: tree,
            fault: inputs.join("fault.json"),
            checker: inputs.join("checker.json"),
            reference_checker: None,
            identities: inputs.join("identities.json"),
            expected_out: out.join("expected.json"),
            evidence_out: out.join("observed.json"),
        });
        issues.extend(record(&mut exit, "intake", &intake));
        if intake.is_ok() {
            let import = super::super::super::importing::run(super::super::super::importing::Paths {
                expected: out.join("expected.json"),
                evidence: out.join("observed.json"),
                checker: inputs.join("checker.json"),
                reference_checker: None,
                work_root: super::directory(&out.join("import-work"))?,
                ledger: out.join("ledger"),
                receipt: out.join("receipt.preserves"),
            });
            issues.extend(record(&mut exit, "import", &import));
        }
    }
    let is_valid = outcome.classification() == "bounded-live-valid" && issues.is_empty();
    debug_assert!(!is_valid || issues.is_empty());
    debug_assert!(out.join("live-reliability").exists());
    Ok(super::Finished {
        classification: if is_valid {
            "bounded-live-valid"
        } else {
            "bounded-live-incomplete"
        }
        .into(),
        verdict: outcome.verdict,
        exit,
        issues,
    })
}

/// Records the step's exit code and returns its issue when it failed.
fn record(
    exit: &mut serde_json::Map<String, serde_json::Value>,
    step: &str,
    result: &molten::failures::Result<()>,
) -> Option<String> {
    exit.insert(step.into(), if result.is_ok() { 0 } else { 1 }.into());
    result.as_ref().err().map(|error| format!("{step}:{error}"))
}

/// The retained files under their intake names.
fn retain(
    tree: &std::path::Path,
    campaign: &molten::live_reliability::intake::Campaign,
) -> molten::failures::Result<()> {
    let files = [
        ("profile.json", &campaign.profile),
        ("targets.json", &campaign.targets),
        ("product-profile.json", &campaign.product_profile),
        ("operation-plan.json", &campaign.plan),
        ("source-artifact.json", &campaign.source_artifact),
        ("history.json", &campaign.history),
        ("live-receipt.json", &campaign.rail_receipt),
        ("teardown.json", &campaign.teardown),
    ];
    for (name, bytes) in files {
        std::fs::write(tree.join(name), bytes).map_err(molten::failures::Failure::from)?;
    }
    for (checker, bytes) in &campaign.reports {
        std::fs::write(tree.join(format!("report-{checker}.json")), bytes).map_err(molten::failures::Failure::from)?;
    }
    for (name, map) in [("effects", &campaign.effects), ("readiness", &campaign.readiness)] {
        let directory = super::directory(&tree.join(name))?;
        for (key, bytes) in map {
            std::fs::write(directory.join(format!("{key}.json")), bytes).map_err(molten::failures::Failure::from)?;
        }
    }
    debug_assert!(tree.join("profile.json").exists());
    debug_assert!(tree.join("history.json").exists());
    Ok(())
}
