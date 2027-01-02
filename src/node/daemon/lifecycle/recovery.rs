//! Receipted classification of a previous run that has a startup but no clean shutdown receipt.
//!
//! Evidence comes from the state root only and is gathered without writing. A recovery writes the
//! classification as the run's terminal observation and a restart health bound to it; a denial
//! writes only its denial receipt. Neither ever writes a shutdown receipt.

const RESTART_DENIED: &str = "node daemon restart denied: previous startup has no clean shutdown receipt";

/// One evidence check: its failures, empty when it holds, and the refs it examined.
struct Check {
    failures: Vec<String>,
    refs: Vec<String>,
}

impl Check {
    fn holds(refs: Vec<String>) -> Self {
        Self {
            failures: Vec::new(),
            refs,
        }
    }

    fn fails(failure: impl Into<String>) -> Self {
        Self {
            failures: vec![failure.into()],
            refs: Vec::new(),
        }
    }
}

/// Durable state-root evidence about an interrupted run.
#[derive(Default)]
struct Evidence {
    startup: Option<crate::kernel::NodeStartupReceipt>,
    run_ref: Option<String>,
    service_lock_ref: Option<String>,
    evidence_refs: Vec<String>,
    adapters: Vec<(String, super::super::records::crashes::AdapterCrashClass)>,
    checks: Vec<(&'static str, bool)>,
    diagnostics: Vec<String>,
}

impl Evidence {
    fn note(&mut self, name: &'static str, outcome: crate::failures::Result<Check>) {
        let check = outcome.unwrap_or_else(|error| Check::fails(error.to_string()));
        self.checks.push((name, check.failures.is_empty()));
        self.diagnostics.extend(check.failures.into_iter().map(|failure| format!("{name}: {failure}")));
        self.evidence_refs.extend(check.refs);
    }

    fn is_recovered(&self) -> bool {
        self.checks.iter().all(|(_, holds)| *holds)
    }
}

/// Classifies the interrupted previous run. Returns the recovery receipt ref, or the unchanged
/// restart denial naming the denial receipt.
// r[impl molten.node.unclean_run_classification]
pub(in super::super) fn classify_unclean_run(
    root: &crate::node_state::DirectoryRoot,
    classifier_binding_ref: &str,
) -> crate::failures::Result<String> {
    let evidence = gather(root);
    let value = super::super::records::crashes::unclean_run_classification_value(
        &super::super::records::crashes::ClassificationValueInput {
            is_recovered: evidence.is_recovered(),
            startup_receipt_ref: evidence.startup.as_ref().map(|startup| startup.receipt_ref.as_str()),
            run_ref: evidence.run_ref.as_deref(),
            classifier_binding_ref,
            evidence_refs: &evidence.evidence_refs,
            adapters: &evidence.adapters,
            checks: &evidence.checks,
            diagnostics: &evidence.diagnostics,
        },
    );
    let reference = crate::codec::canonical_hash(&value)?;
    let Some(startup) = evidence.startup.as_ref().filter(|_| evidence.is_recovered()) else {
        super::super::store::storage::write_preserves(
            root,
            &super::super::store::storage::fixed_node_path(
                super::super::vocabulary::settings::UNCLEAN_RUN_DENIAL_FILE,
            )?,
            &value,
        )?;
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{RESTART_DENIED} (unclean-run classification denied receipt={reference}: {})",
            evidence.diagnostics.join("; ")
        )));
    };
    super::super::store::tracking::write_node_run_classification_observation(root, &value)?;
    if let Some(lock_ref) = evidence.service_lock_ref.as_deref() {
        super::super::ops::draining::remove_service_lock(root, lock_ref)?;
    }
    write_classified_restart_health(root, startup, &reference)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(evidence.is_recovered());
    Ok(reference)
}

/// The refusal `deny` keeps: today's error, with no write.
pub(in super::super) fn unclean_restart_denial() -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(RESTART_DENIED)
}

fn gather(root: &crate::node_state::DirectoryRoot) -> Evidence {
    let mut evidence = Evidence::default();
    match super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)
        .and_then(|path| super::super::store::storage::read_preserves(root, &path))
        .and_then(|value| crate::kernel::parse_node_startup_receipt(&value))
    {
        Ok(startup) => evidence.startup = Some(startup),
        Err(error) => evidence.diagnostics.push(format!("previous startup receipt unreadable: {error}")),
    }
    let startup_ref = evidence.startup.as_ref().map(|startup| startup.receipt_ref.clone());
    let run = interrupted_run(root, evidence.startup.as_ref());
    // An interrupted-run check that holds examined [startup, run, node lock].
    evidence.run_ref = run.as_ref().ok().and_then(|check| check.refs.get(1).cloned());
    evidence.note("startup-run-bound", run);
    evidence.note("no-pending-control-requests", pending_requests(root));
    let service_lock = service_lock(root, startup_ref.as_deref());
    evidence.service_lock_ref = service_lock.as_ref().ok().and_then(|check| check.refs.first().cloned());
    evidence.note("service-lock-bound", service_lock);
    evidence.note("no-open-jobs", open_jobs(root));
    let adapters = adapter_classes(root, evidence.startup.as_ref());
    evidence.adapters = adapters.as_ref().cloned().unwrap_or_default();
    evidence.note("adapter-crash-classes-known", adapters.and_then(|classes| adapter_check(&classes)));
    debug_assert_eq!(evidence.checks.len(), 5);
    debug_assert!(evidence.startup.is_some() || !evidence.diagnostics.is_empty());
    evidence
}

/// The previous startup and its current-run binding parse and agree, and the run was active.
fn interrupted_run(
    root: &crate::node_state::DirectoryRoot,
    startup: Option<&crate::kernel::NodeStartupReceipt>,
) -> crate::failures::Result<Check> {
    let Some(startup) = startup else {
        return Ok(Check::fails("previous startup receipt is unreadable"));
    };
    let observations = super::super::store::tracking::read_node_run_observations(root, &startup.receipt_ref)?;
    if observations.classify("shutdown", None, false).lifecycle != crate::kernel::NodeRunLifecycle::Active {
        return Ok(Check::fails("previous run is not an active run interrupted before shutdown"));
    }
    let lock = super::super::store::storage::read_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?,
    )?;
    Ok(Check::holds(vec![
        startup.receipt_ref.clone(),
        observations.run_ref().to_string(),
        crate::codec::canonical_hash(&lock)?,
    ]))
}

/// No control request is pending. An inbox entry stays until its dispatch is archived, so this also
/// covers a request a killed serve run processed but never archived.
fn pending_requests(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Check> {
    let pending = super::super::store::leases::pending_control_requests(root)?;
    if pending.is_empty() {
        return Ok(Check::holds(Vec::new()));
    }
    let names = pending.iter().map(|request| request.entry.name.as_str()).collect::<Vec<_>>();
    Ok(Check::fails(format!("{} pending control requests: {}", names.len(), names.join(", "))))
}

/// A control-service lock left by a killed serve run must bind the previous startup.
fn service_lock(root: &crate::node_state::DirectoryRoot, startup_ref: Option<&str>) -> crate::failures::Result<Check> {
    let path = crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    if !root.try_exists(&path)? {
        return Ok(Check::holds(Vec::new()));
    }
    let value = super::super::store::storage::read_preserves(root, &path)?;
    let (lock_startup_ref, _) = parse_service_lock(&value)?;
    if Some(lock_startup_ref.as_str()) != startup_ref {
        return Ok(Check::fails("control-service lock binds another startup"));
    }
    Ok(Check::holds(vec![crate::codec::canonical_hash(&value)?]))
}

/// The last health receipt, when one exists, records no open job.
fn open_jobs(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<Check> {
    let path = super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::HEALTH_FILE)?;
    if !root.try_exists(&path)? {
        return Ok(Check::holds(Vec::new()));
    }
    let health = crate::kernel::parse_node_health_receipt(&super::super::store::storage::read_preserves(root, &path)?)?;
    if !health.open_job_refs.is_empty() {
        return Ok(Check::fails(format!(
            "health {} records open jobs {}",
            health.receipt_ref,
            health.open_job_refs.join(", ")
        )));
    }
    Ok(Check::holds(vec![health.receipt_ref]))
}

/// The startup a 10- or 11-field service lock binds, and whether an 11-field lock recorded native
/// hosting (a 10-field lock predates the record).
fn parse_service_lock(value: &preserves::IOValue) -> crate::failures::Result<(String, bool)> {
    let fields = value
        .collect_simple_record("node-control-service-lock-v1", Some(11))
        .or_else(|| value.collect_simple_record("node-control-service-lock-v1", Some(10)))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-service-lock-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_SERVICE_LOCK_SCHEMA,
        crate::codec::FieldLabel("node control service lock"),
    )?;
    let startup_ref = super::super::records::fields::record_string(&fields[2], "startup")?;
    let has_hosting_record = value.collect_simple_record("node-control-service-lock-v1", Some(11)).is_some();
    let is_hosting =
        has_hosting_record && super::super::records::fields::record_string(&fields[10], "native-hosting")? == "true";
    Ok((startup_ref, is_hosting))
}

/// Whether the interrupted serve run recorded native hosting in its service lock.
fn run_recorded_hosting(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<bool> {
    let path = crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    if !root.try_exists(&path)? {
        return Ok(false);
    }
    Ok(parse_service_lock(&super::super::store::storage::read_preserves(root, &path)?)?.1)
}

/// Native hosting counts as selected when the interrupted serve run recorded it in its lock, or
/// when the root selects it now (the only evidence for a run killed outside a serve run).
fn adapter_classes(
    root: &crate::node_state::DirectoryRoot,
    startup: Option<&crate::kernel::NodeStartupReceipt>,
) -> crate::failures::Result<Vec<(String, super::super::records::crashes::AdapterCrashClass)>> {
    let startup =
        startup.ok_or_else(|| crate::failures::Failure::invalid_harness("previous startup receipt is unreadable"))?;
    let is_hosting = run_recorded_hosting(root)?
        || root.try_exists(&crate::node_state::RelativePath::parse(
            super::super::vocabulary::settings::NATIVE_HOSTING_SELECTOR,
        )?)?;
    Ok(startup
        .adapters
        .iter()
        .map(|adapter| {
            (adapter.name.clone(), super::super::records::crashes::adapter_crash_class(&adapter.name, is_hosting))
        })
        .collect())
}

/// Every adapter the previous startup started has a stateless or durable-local crash class.
fn adapter_check(
    classes: &[(String, super::super::records::crashes::AdapterCrashClass)],
) -> crate::failures::Result<Check> {
    let unknown = classes
        .iter()
        .filter(|(_, class)| !class.is_recoverable())
        .map(|(name, class)| format!("adapter {name} has crash class {}", class.label()))
        .collect::<Vec<_>>();
    if unknown.is_empty() {
        return Ok(Check::holds(Vec::new()));
    }
    Ok(Check {
        failures: unknown,
        refs: Vec::new(),
    })
}

/// Restart health for a classified run: bound to the previous startup and, as its second head, to
/// the classification; it names no shutdown receipt.
fn write_classified_restart_health(
    root: &crate::node_state::DirectoryRoot,
    startup: &crate::kernel::NodeStartupReceipt,
    classification_ref: &str,
) -> crate::failures::Result<()> {
    let head_refs = vec![startup.receipt_ref.clone(), classification_ref.to_string()];
    let value = crate::kernel::node_health_receipt_value(&crate::kernel::HealthReceiptValueInput {
        decision: "pass",
        startup_receipt_ref: &startup.receipt_ref,
        shutdown_receipt_ref: None,
        adapter_receipts: &startup.adapters,
        index_receipt_refs: &super::super::store::storage::index_receipt_refs(root)?,
        head_refs: &head_refs,
        open_job_refs: &[],
        // No shutdown receipt bounds the interrupted run's effects, so it is not replay-eligible.
        replay_is_eligible: false,
        diagnostics: &[],
    })?;
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::HEALTH_FILE)?,
        &value,
    )
}
