//! `molten reliability campaign`: run one admitted cohort campaign against the guest VMs (or, with
//! `--dry-run`, against the in-memory cohort), retain everything under `--out`, and for workload
//! campaigns run `intake` and `import` on the retained files. Every run is in denial mode; a dry
//! run says so in its summary and is never evidence.

pub(in super::super) struct Paths {
    pub config: std::path::PathBuf,
    pub out: std::path::PathBuf,
    pub dry_run: bool,
}

/// What one scenario run reports into `summary.json`.
struct Finished {
    classification: String,
    verdict: String,
    exit: serde_json::Map<String, serde_json::Value>,
    issues: Vec<String>,
}

pub(in super::super) fn run(paths: Paths) -> molten::failures::Result<()> {
    let config: molten::live_reliability::campaign::config::Selection = super::super::read(&paths.config)?;
    let admitted = molten::live_reliability::campaign::config::admit(config)?;
    let out = prepare(&paths.out)?;
    // The admitted selection, which the summary binds by digest: what an evidence bundle derives
    // the run's scenario, cohort and plan from.
    let selection = serde_json::to_vec_pretty(&admitted.config)
        .map_err(|error| molten::failures::Failure::invalid_harness(error.to_string()))?;
    std::fs::write(out.join(molten::live_reliability::campaign::content::SELECTION_FILE), &selection)
        .map_err(molten::failures::Failure::from)?;
    let inputs = out.join("import-inputs");
    super::super::write(&inputs.join("checker.json"), &admitted.config.checker)?;
    super::super::write(&inputs.join("identities.json"), &admitted.config.identities)?;
    let checker = super::livecohort::Checker {
        config: inputs.join("checker.json"),
        work_root: directory(&out.join("check-work"))?,
    };
    let (finished, effects) = if paths.dry_run {
        let cohort = molten::live_reliability::campaign::simulated::Cohort::new(&admitted.config, None);
        let ports = molten::live_reliability::campaign::ports::Bindings {
            remote: &cohort,
            client: &cohort,
            clock: &cohort,
            checker: &checker,
        };
        scenario(&molten::live_reliability::campaign::effects::Session::new(&admitted, ports), &out, true)?
    } else {
        let client = super::livecohort::Client::open(&admitted.config)?;
        let clock = super::livecohort::Clock::start()?;
        let ports = molten::live_reliability::campaign::ports::Bindings {
            remote: &super::livecohort::Ssh,
            client: &client,
            clock: &clock,
            checker: &checker,
        };
        scenario(&molten::live_reliability::campaign::effects::Session::new(&admitted, ports), &out, false)?
    };
    std::fs::write(out.join("effects.jsonl"), &effects).map_err(molten::failures::Failure::from)?;
    let summary = summary(&admitted.config, paths.dry_run, &finished, (&effects, &selection));
    super::super::write(&out.join("summary.json"), &summary)?;
    println!(
        "{}",
        serde_json::to_string(&summary)
            .map_err(|error| molten::failures::Failure::invalid_harness(error.to_string()))?
    );
    // A dry run has no member readiness material, so it is never bounded-live evidence; it
    // succeeds once the driver completed and the summary states what a live run would lack.
    if !paths.dry_run && finished.classification != "bounded-live-valid" {
        return Err(molten::failures::Failure::invalid_harness(format!("campaign {}", finished.classification)));
    }
    debug_assert!(out.join("summary.json").exists());
    debug_assert!(paths.dry_run || finished.classification == "bounded-live-valid");
    Ok(())
}

/// A dry run never carries a bounded-live classification: it reports `dry-run-complete` or
/// `dry-run-incomplete` with the shortfalls a live run would have to close.
fn summary(
    config: &molten::live_reliability::campaign::config::Selection,
    dry_run: bool,
    finished: &Finished,
    (effects, selection): (&[u8], &[u8]),
) -> serde_json::Value {
    let scenario = serde_json::to_value(&config.scenario)
        .ok()
        .and_then(|value| value["kind"].as_str().map(str::to_owned));
    let classification = match (dry_run, finished.classification == "bounded-live-valid") {
        (false, _) => finished.classification.as_str(),
        (true, true) => "dry-run-complete",
        (true, false) => "dry-run-incomplete",
    };
    serde_json::json!({"schema":molten::live_reliability::campaign::SUMMARY_SCHEMA,"run_id":config.run_id,
        "environment":config.environment,"aspen_rev":config.aspen_rev,"mode":if dry_run { "dry-run" } else { "live" },
        "production_admission":molten::live_reliability::campaign::DENIAL_MODE,"scenario":scenario,
        "classification":classification,"checker_verdict":finished.verdict,"exit":finished.exit,
        "issues":finished.issues,"effects_ref":molten::live_reliability::campaign::digest(effects),
        "selection_ref":molten::live_reliability::campaign::digest(selection),
        "source_binding_ref":config.source_binding_ref})
}

/// The output directory: created, or existing and empty.
fn prepare(out: &std::path::Path) -> molten::failures::Result<std::path::PathBuf> {
    std::fs::create_dir_all(out).map_err(molten::failures::Failure::from)?;
    let mut entries = std::fs::read_dir(out).map_err(molten::failures::Failure::from)?;
    if entries.next().is_some() {
        return Err(molten::failures::Failure::invalid_harness("campaign output directory is not empty"));
    }
    directory(&out.join("import-inputs"))?;
    Ok(out.to_path_buf())
}

fn directory(path: &std::path::Path) -> molten::failures::Result<std::path::PathBuf> {
    std::fs::create_dir_all(path).map_err(molten::failures::Failure::from)?;
    Ok(path.to_path_buf())
}

fn scenario(
    session: &molten::live_reliability::campaign::effects::Session<'_>,
    out: &std::path::Path,
    dry_run: bool,
) -> molten::failures::Result<(Finished, Vec<u8>)> {
    let endpoints = session.admitted.endpoints();
    let finished = match &session.config().scenario {
        molten::live_reliability::campaign::config::Scenario::Workload { .. } => {
            workloads::workload(session, out, dry_run)?
        }
        molten::live_reliability::campaign::config::Scenario::StaleEpochReplay { .. } => {
            let transcript = molten::live_reliability::campaign::replay::run(session)?;
            transcribed(
                out,
                "replay-transcript.json",
                &transcript,
                molten::live_reliability::campaign::replay::validate(&transcript, &endpoints),
            )?
        }
        molten::live_reliability::campaign::config::Scenario::MembershipProbes { .. } => {
            let transcript = molten::live_reliability::campaign::membership::run(session)?;
            let validated = molten::live_reliability::campaign::membership::validate(&transcript, &endpoints);
            transcribed(out, "membership-transcript.json", &transcript, validated)?
        }
        molten::live_reliability::campaign::config::Scenario::ResourceSoak { .. } => {
            let soak = molten::live_reliability::campaign::sampler::run(session)?;
            let validated = soak
                .issue
                .clone()
                .map_or(Ok(()), |issue| Err(molten::live_reliability::campaign::Denial::new(format!("soak:{issue}"))));
            transcribed(out, "soak.json", &soak, validated)?
        }
        molten::live_reliability::campaign::config::Scenario::OperatorRecovery { .. } => {
            let transcript = molten::live_reliability::campaign::runbook::run(session)?;
            transcribed(
                out,
                "runbook-transcript.json",
                &transcript,
                molten::live_reliability::campaign::runbook::validate(&transcript, &endpoints),
            )?
        }
    };
    debug_assert!(!finished.classification.is_empty());
    debug_assert!(!endpoints.is_empty());
    Ok((finished, session.effects_jsonl()))
}

fn transcribed<T: serde::Serialize>(
    out: &std::path::Path,
    name: &str,
    transcript: &T,
    validated: Result<(), molten::live_reliability::campaign::Denial>,
) -> molten::failures::Result<Finished> {
    super::super::write(&out.join(name), transcript)?;
    let issues: Vec<String> = validated.err().map(|denial| denial.0).into_iter().collect();
    Ok(Finished {
        classification: if issues.is_empty() {
            "bounded-live-valid"
        } else {
            "bounded-live-incomplete"
        }
        .into(),
        verdict: "not-applicable".into(),
        exit: serde_json::Map::new(),
        issues,
    })
}

mod workloads;
