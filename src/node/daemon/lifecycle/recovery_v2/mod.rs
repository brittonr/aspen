//! Versioned `--unclean-restart classify-v2` WAL intent reconciliation and fail-closed quarantine.
//!
//! Leaves legacy `--unclean-restart deny` and `--unclean-restart classify` (`v1`) completely
//! untouched. Reconciles cleanly checksummed local WAL intents, projects interrupted pre-effect
//! external intents strictly as `Uncertain` without silent replay, and fails closed into
//! `molten_playback::quarantine` on any corruption, mismatch, or unknown adapter crash class.

// r[impl molten.node.unclean_run_classification_v2]

#[path = "../v2/probes.rs"]
mod probes;

const RESTART_DENIED: &str = "node daemon restart denied: previous startup has no clean shutdown receipt";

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
        outcome: crate::failures::Result<probes::CheckV2>,
        fallback: molten_playback::quarantine::WalQuarantineReason,
    ) {
        let check = outcome.unwrap_or_else(|error| probes::CheckV2::fails(fallback, error.to_string(), None));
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
        super::super::store::storage::write_preserves(
            root,
            &super::super::store::storage::fixed_node_path(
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
    super::super::store::tracking::write_node_run_classification_observation(root, &value)?;
    if let Some(lock_ref) = evidence.service_lock_ref.as_deref() {
        super::super::ops::draining::remove_service_lock(root, lock_ref)?;
    }
    probes::write_classified_v2_restart_health(root, startup, &reference)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(evidence.is_recovered());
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
    debug_assert!(!detail.is_empty());
    debug_assert!(!node_id.is_empty());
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

fn load_identity_and_startup(root: &crate::node_state::DirectoryRoot, evidence: &mut EvidenceV2) {
    if let Ok(path) = super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::IDENTITY_FILE)
        && let Ok(val) = super::super::store::storage::read_preserves(root, &path)
        && let Ok(identity) = crate::credential::parse_identity(&val)
    {
        evidence.node_id = identity.node_id;
    }

    match super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)
        .and_then(|path| super::super::store::storage::read_preserves(root, &path))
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
    debug_assert!(evidence.startup.is_some() || evidence.quarantine_reason.is_some());
    debug_assert!(evidence.startup.is_some() || !evidence.diagnostics.is_empty());
}

fn gather_v2(root: &crate::node_state::DirectoryRoot) -> EvidenceV2 {
    let mut evidence = EvidenceV2::default();
    load_identity_and_startup(root, &mut evidence);

    let startup_ref = evidence.startup.as_ref().map(|startup| startup.receipt_ref.clone());
    let run = probes::interrupted_run_v2(root, evidence.startup.as_ref());
    evidence.run_ref = run.as_ref().ok().and_then(|check| check.refs.get(1).cloned());
    evidence.note("startup-run-bound", run, molten_playback::quarantine::WalQuarantineReason::StartupBindingMismatch);

    let service_lock = probes::service_lock_v2(root, startup_ref.as_deref());
    evidence.service_lock_ref = service_lock.as_ref().ok().and_then(|check| check.refs.first().cloned());
    evidence.note(
        "service-lock-bound",
        service_lock,
        molten_playback::quarantine::WalQuarantineReason::ServiceLockBindingMismatch,
    );

    let adapters = probes::adapter_classes_v2(root, evidence.startup.as_ref());
    evidence.adapters = adapters.as_ref().cloned().unwrap_or_default();
    evidence.note(
        "adapter-crash-classes-known",
        adapters.and_then(|classes| probes::adapter_check_v2(&classes)),
        molten_playback::quarantine::WalQuarantineReason::UnknownAdapterCrashClass,
    );

    let wal_check = evaluate_wal_intents_v2(root, startup_ref.as_deref(), &mut evidence);
    evidence.note(
        "wal-intents-verified",
        wal_check,
        molten_playback::quarantine::WalQuarantineReason::CorruptOrTruncatedWalFrame,
    );
    debug_assert_eq!(evidence.checks.len(), 4);
    debug_assert!(evidence.is_recovered() || !evidence.diagnostics.is_empty());
    evidence
}

fn evaluate_wal_intents_v2(
    root: &crate::node_state::DirectoryRoot,
    startup_ref: Option<&str>,
    evidence: &mut EvidenceV2,
) -> crate::failures::Result<probes::CheckV2> {
    let Some(expected_ref) = startup_ref else {
        return Ok(probes::CheckV2::fails(
            molten_playback::quarantine::WalQuarantineReason::TamperedStartupReceipt,
            "cannot verify WAL intents without a valid startup receipt",
            None,
        ));
    };
    match super::journal::reconcile_wal_intents_with_root(root, expected_ref) {
        Ok(wal) => {
            evidence.reconciled_intent_refs = wal.reconciled_intent_refs;
            evidence.uncertain_effects = wal.uncertain_effects;
            Ok(probes::CheckV2::holds(wal.evidence_refs))
        }
        Err(err) => Ok(probes::CheckV2::fails(err.reason, err.detail, err.failed_record_id)),
    }
}
