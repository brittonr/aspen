//! Versioned `--unclean-restart classify-v2` WAL intent reconciliation and fail-closed quarantine.
//!
//! Leaves legacy `--unclean-restart deny` and `--unclean-restart classify` (`v1`) completely
//! untouched. Reconciles cleanly checksummed local WAL intents, projects interrupted pre-effect
//! external intents strictly as `Uncertain` without silent replay, and fails closed into
//! `molten_playback::quarantine` on any corruption, mismatch, or unknown adapter crash class.

// r[impl molten.node.unclean_run_classification_v2]

const RESTART_DENIED: &str = "node daemon restart denied: previous startup has no clean shutdown receipt";

struct CheckV2 {
    failures: Vec<String>,
    refs: Vec<String>,
    quarantine_reason: Option<(molten_playback::quarantine::WalQuarantineReason, Option<String>)>,
}

impl CheckV2 {
    fn holds(refs: Vec<String>) -> Self {
        Self {
            failures: Vec::new(),
            refs,
            quarantine_reason: None,
        }
    }

    fn fails(
        reason: molten_playback::quarantine::WalQuarantineReason,
        failure: impl Into<String>,
        failed_record_id: Option<String>,
    ) -> Self {
        Self {
            failures: vec![failure.into()],
            refs: Vec::new(),
            quarantine_reason: Some((reason, failed_record_id)),
        }
    }
}

#[derive(Default)]
struct EvidenceV2 {
    node_id: String,
    startup: Option<crate::kernel::NodeStartupReceipt>,
    run_ref: Option<String>,
    service_lock_ref: Option<String>,
    evidence_refs: Vec<String>,
    adapters: Vec<(String, super::super::records::crashes::AdapterCrashClass)>,
    reconciled_intent_refs: Vec<String>,
    uncertain_effects: Vec<super::super::records::crashes::UncertainExternalEffectProjection>,
    checks: Vec<(&'static str, bool)>,
    diagnostics: Vec<String>,
    quarantine_reason: Option<(molten_playback::quarantine::WalQuarantineReason, Option<String>)>,
}

impl EvidenceV2 {
    fn note(
        &mut self,
        name: &'static str,
        outcome: crate::failures::Result<CheckV2>,
        fallback: molten_playback::quarantine::WalQuarantineReason,
    ) {
        let check = outcome.unwrap_or_else(|error| CheckV2::fails(fallback, error.to_string(), None));
        self.checks.push((name, check.failures.is_empty()));
        if self.quarantine_reason.is_none()
            && let Some(reason) = check.quarantine_reason
        {
            self.quarantine_reason = Some(reason);
        }
        self.diagnostics.extend(check.failures.into_iter().map(|failure| format!("{name}: {failure}")));
        self.evidence_refs.extend(check.refs);
    }

    fn is_recovered(&self) -> bool {
        self.checks.iter().all(|(_, holds)| *holds)
    }
}

/// Classifies an interrupted continuous-daemon run under `--unclean-restart classify-v2`.
// r[impl molten.node.unclean_run_classification_v2]
pub(in super::super) fn classify_unclean_run_v2(
    root: &crate::node_state::DirectoryRoot,
    classifier_binding_ref: &str,
) -> crate::failures::Result<String> {
    let evidence = gather_v2(root);
    let startup_ref = evidence.startup.as_ref().map(|startup| startup.receipt_ref.as_str());
    let quarantine = build_quarantine_if_needed(&evidence, startup_ref)?;
    let value = super::super::records::crashes::unclean_run_classification_v2_value(
        &super::super::records::crashes::ClassificationV2ValueInput {
            is_recovered: quarantine.is_none(),
            startup_receipt_ref: startup_ref,
            run_ref: evidence.run_ref.as_deref(),
            classifier_binding_ref,
            evidence_refs: &evidence.evidence_refs,
            adapters: &evidence.adapters,
            reconciled_intent_refs: &evidence.reconciled_intent_refs,
            uncertain_effects: &evidence.uncertain_effects,
            quarantine_ref: quarantine.as_ref().map(|record| record.quarantine_ref.as_str()),
            checks: &evidence.checks,
            diagnostics: &evidence.diagnostics,
        },
    );
    let reference = crate::codec::canonical_hash(&value)?;

    if let Some(quarantine_record) = quarantine {
        super::super::state::storage::write_preserves(
            root,
            &super::super::state::storage::fixed_node_path(
                super::super::vocabulary::settings::UNCLEAN_RUN_DENIAL_FILE,
            )?,
            &value,
        )?;
        return Err(crate::failures::Failure::invalid_harness(format!(
            "{RESTART_DENIED} (unclean-run classification-v2 quarantined receipt={reference} quarantine={}: {})",
            quarantine_record.quarantine_ref,
            evidence.diagnostics.join("; ")
        )));
    }

    let startup = evidence
        .startup
        .as_ref()
        .ok_or_else(|| crate::failures::Failure::invalid_harness("missing startup receipt after classify-v2 checks"))?;
    super::super::state::tracking::write_node_run_classification_observation(root, &value)?;
    if let Some(lock_ref) = evidence.service_lock_ref.as_deref() {
        super::super::service::draining::remove_service_lock(root, lock_ref)?;
    }
    write_classified_v2_restart_health(root, startup, &reference)?;
    Ok(reference)
}

fn build_quarantine_if_needed(
    evidence: &EvidenceV2,
    startup_ref: Option<&str>,
) -> crate::failures::Result<Option<molten_playback::quarantine::WalQuarantineRecord>> {
    if evidence.is_recovered() && evidence.startup.is_some() {
        return Ok(None);
    }
    let (reason, failed_record_id) = evidence
        .quarantine_reason
        .clone()
        .unwrap_or((molten_playback::quarantine::WalQuarantineReason::TamperedStartupReceipt, None));
    let detail = if evidence.diagnostics.is_empty() {
        "unclean-run classify-v2 refused recovery".to_owned()
    } else {
        evidence.diagnostics.join("; ")
    };
    let node_id = if evidence.node_id.is_empty() {
        "node:unknown"
    } else {
        evidence.node_id.as_str()
    };
    molten_playback::quarantine::build_wal_quarantine_record(&molten_playback::quarantine::WalQuarantineInput {
        node_id,
        startup_receipt_ref: startup_ref,
        run_ref: evidence.run_ref.as_deref(),
        wal_store_locator: super::super::vocabulary::settings::CONTROL_SERVICE_WAL_INTENTS_DIR,
        reason,
        detail: &detail,
        failed_record_id: failed_record_id.as_deref(),
        evidence_refs: &evidence.evidence_refs,
    })
    .map(Some)
}

fn gather_v2(root: &crate::node_state::DirectoryRoot) -> EvidenceV2 {
    let mut evidence = EvidenceV2::default();
    if let Ok(path) = super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::IDENTITY_FILE)
        && let Ok(val) = super::super::state::storage::read_preserves(root, &path)
        && let Ok(identity) = crate::credential::parse_identity(&val)
    {
        evidence.node_id = identity.node_id;
    }

    match super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)
        .and_then(|path| super::super::state::storage::read_preserves(root, &path))
        .and_then(|value| crate::kernel::parse_node_startup_receipt(&value))
    {
        Ok(startup) if startup.decision == "pass" => evidence.startup = Some(startup),
        Ok(startup) => {
            evidence
                .diagnostics
                .push(format!("previous startup receipt has non-pass decision `{}`", startup.decision));
            evidence.quarantine_reason =
                Some((molten_playback::quarantine::WalQuarantineReason::TamperedStartupReceipt, None));
        }
        Err(error) => {
            evidence.diagnostics.push(format!("previous startup receipt unreadable: {error}"));
            evidence.quarantine_reason =
                Some((molten_playback::quarantine::WalQuarantineReason::TamperedStartupReceipt, None));
        }
    }

    let startup_ref = evidence.startup.as_ref().map(|startup| startup.receipt_ref.clone());
    let run = interrupted_run_v2(root, evidence.startup.as_ref());
    evidence.run_ref = run.as_ref().ok().and_then(|check| check.refs.get(1).cloned());
    evidence.note("startup-run-bound", run, molten_playback::quarantine::WalQuarantineReason::StartupBindingMismatch);

    let service_lock = service_lock_v2(root, startup_ref.as_deref());
    evidence.service_lock_ref = service_lock.as_ref().ok().and_then(|check| check.refs.first().cloned());
    evidence.note(
        "service-lock-bound",
        service_lock,
        molten_playback::quarantine::WalQuarantineReason::ServiceLockBindingMismatch,
    );

    let adapters = adapter_classes_v2(root, evidence.startup.as_ref());
    evidence.adapters = adapters.as_ref().cloned().unwrap_or_default();
    evidence.note(
        "adapter-crash-classes-known",
        adapters.and_then(|classes| adapter_check_v2(&classes)),
        molten_playback::quarantine::WalQuarantineReason::UnknownAdapterCrashClass,
    );

    let wal_check = match startup_ref.as_deref() {
        Some(expected_ref) => match super::wal::reconcile_wal_intents_with_root(root, expected_ref) {
            Ok(wal) => {
                evidence.reconciled_intent_refs = wal.reconciled_intent_refs;
                evidence.uncertain_effects = wal.uncertain_effects;
                Ok(CheckV2::holds(wal.evidence_refs))
            }
            Err(err) => Ok(CheckV2::fails(err.reason, err.detail, err.failed_record_id)),
        },
        None => Ok(CheckV2::fails(
            molten_playback::quarantine::WalQuarantineReason::TamperedStartupReceipt,
            "cannot verify WAL intents without a valid startup receipt",
            None,
        )),
    };
    evidence.note(
        "wal-intents-verified",
        wal_check,
        molten_playback::quarantine::WalQuarantineReason::CorruptOrTruncatedWalFrame,
    );
    evidence
}

fn interrupted_run_v2(
    root: &crate::node_state::DirectoryRoot,
    startup: Option<&crate::kernel::NodeStartupReceipt>,
) -> crate::failures::Result<CheckV2> {
    let Some(startup) = startup else {
        return Ok(CheckV2::fails(
            molten_playback::quarantine::WalQuarantineReason::TamperedStartupReceipt,
            "previous startup receipt is unreadable or tampered",
            None,
        ));
    };
    let observations = super::super::state::tracking::read_node_run_observations(root, &startup.receipt_ref)?;
    if observations.classify("shutdown", None, false).lifecycle != crate::kernel::NodeRunLifecycle::Active {
        return Ok(CheckV2::fails(
            molten_playback::quarantine::WalQuarantineReason::StartupBindingMismatch,
            "previous run is not an active run interrupted before shutdown",
            None,
        ));
    }
    let lock = super::super::state::storage::read_preserves(
        root,
        &super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?,
    )?;
    Ok(CheckV2::holds(vec![
        startup.receipt_ref.clone(),
        observations.run_ref().to_owned(),
        crate::codec::canonical_hash(&lock)?,
    ]))
}

fn service_lock_v2(
    root: &crate::node_state::DirectoryRoot,
    startup_ref: Option<&str>,
) -> crate::failures::Result<CheckV2> {
    let path = crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    if !root.try_exists(&path)? {
        return Ok(CheckV2::holds(Vec::new()));
    }
    let value = super::super::state::storage::read_preserves(root, &path)?;
    let (lock_startup_ref, _) = parse_service_lock_v2(&value)?;
    if Some(lock_startup_ref.as_str()) != startup_ref {
        return Ok(CheckV2::fails(
            molten_playback::quarantine::WalQuarantineReason::ServiceLockBindingMismatch,
            "control-service lock binds another startup",
            None,
        ));
    }
    Ok(CheckV2::holds(vec![crate::codec::canonical_hash(&value)?]))
}

fn parse_service_lock_v2(value: &preserves::IOValue) -> crate::failures::Result<(String, bool)> {
    let fields = value
        .collect_simple_record("node-control-service-lock-v1", Some(11))
        .or_else(|| value.collect_simple_record("node-control-service-lock-v1", Some(10)))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-control-service-lock-v1 ...>"))?;
    super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_SERVICE_LOCK_SCHEMA,
        "node control service lock",
    )?;
    let startup_ref = super::super::records::fields::record_string(&fields[2], "startup")?;
    let has_hosting = value.collect_simple_record("node-control-service-lock-v1", Some(11)).is_some();
    let is_hosting =
        has_hosting && super::super::records::fields::record_string(&fields[10], "native-hosting")? == "true";
    Ok((startup_ref, is_hosting))
}

fn adapter_classes_v2(
    root: &crate::node_state::DirectoryRoot,
    startup: Option<&crate::kernel::NodeStartupReceipt>,
) -> crate::failures::Result<Vec<(String, super::super::records::crashes::AdapterCrashClass)>> {
    let startup =
        startup.ok_or_else(|| crate::failures::Failure::invalid_harness("previous startup receipt is unreadable"))?;
    let lock_path =
        crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    let has_recorded_hosting = if root.try_exists(&lock_path)? {
        parse_service_lock_v2(&super::super::state::storage::read_preserves(root, &lock_path)?)?.1
    } else {
        false
    };
    let is_hosting = has_recorded_hosting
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

fn adapter_check_v2(
    classes: &[(String, super::super::records::crashes::AdapterCrashClass)],
) -> crate::failures::Result<CheckV2> {
    let unknown = classes
        .iter()
        .filter(|(_, class)| !class.is_recoverable())
        .map(|(name, class)| format!("adapter {name} has crash class {}", class.label()))
        .collect::<Vec<_>>();
    if unknown.is_empty() {
        return Ok(CheckV2::holds(Vec::new()));
    }
    Ok(CheckV2 {
        failures: unknown,
        refs: Vec::new(),
        quarantine_reason: Some((molten_playback::quarantine::WalQuarantineReason::UnknownAdapterCrashClass, None)),
    })
}

fn write_classified_v2_restart_health(
    root: &crate::node_state::DirectoryRoot,
    startup: &crate::kernel::NodeStartupReceipt,
    classification_ref: &str,
) -> crate::failures::Result<()> {
    let head_refs = vec![startup.receipt_ref.clone(), classification_ref.to_owned()];
    let value = crate::kernel::node_health_receipt_value(&crate::kernel::HealthReceiptValueInput {
        decision: "pass",
        startup_receipt_ref: &startup.receipt_ref,
        shutdown_receipt_ref: None,
        adapter_receipts: &startup.adapters,
        index_receipt_refs: &super::super::state::storage::index_receipt_refs(root)?,
        head_refs: &head_refs,
        open_job_refs: &[],
        replay_is_eligible: false,
        diagnostics: &[],
    })?;
    super::super::state::storage::publish_preserves(
        root,
        &super::super::state::storage::fixed_node_path(super::super::vocabulary::settings::HEALTH_FILE)?,
        &value,
    )
}
