//! Individual `classify-v2` verification probes and restart health publication.

pub(super) struct CheckV2 {
    pub(super) failures: Vec<String>,
    pub(super) refs: Vec<String>,
    pub(super) quarantine_reason: Option<(molten_playback::quarantine::WalQuarantineReason, Option<String>)>,
}

impl CheckV2 {
    pub(super) fn holds(refs: Vec<String>) -> Self {
        Self {
            failures: Vec::new(),
            refs,
            quarantine_reason: None,
        }
    }

    pub(super) fn fails(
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

pub(super) fn interrupted_run_v2(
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
    let observations = super::super::super::store::tracking::read_node_run_observations(root, &startup.receipt_ref)?;
    if observations.classify("shutdown", None, false).lifecycle != crate::kernel::NodeRunLifecycle::Active {
        return Ok(CheckV2::fails(
            molten_playback::quarantine::WalQuarantineReason::StartupBindingMismatch,
            "previous run is not an active run interrupted before shutdown",
            None,
        ));
    }
    let lock = super::super::super::store::storage::read_preserves(
        root,
        &super::super::super::store::storage::fixed_node_path(
            super::super::super::vocabulary::settings::CONTROL_LOCK_FILE,
        )?,
    )?;
    let lock_ref = crate::codec::canonical_hash(&lock)?;
    debug_assert!(!startup.receipt_ref.is_empty());
    debug_assert!(!lock_ref.is_empty());
    Ok(CheckV2::holds(vec![startup.receipt_ref.clone(), observations.run_ref().to_owned(), lock_ref]))
}

pub(super) fn service_lock_v2(
    root: &crate::node_state::DirectoryRoot,
    startup_ref: Option<&str>,
) -> crate::failures::Result<CheckV2> {
    let path =
        crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    if !root.try_exists(&path)? {
        return Ok(CheckV2::holds(Vec::new()));
    }
    let value = super::super::super::store::storage::read_preserves(root, &path)?;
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
    super::super::super::records::guards::require_schema(
        &fields[0],
        crate::codec::NODE_CONTROL_SERVICE_LOCK_SCHEMA,
        crate::codec::FieldLabel("node control service lock"),
    )?;
    let startup_ref = super::super::super::records::fields::record_string(&fields[2], "startup")?;
    let has_hosting = value.collect_simple_record("node-control-service-lock-v1", Some(11)).is_some();
    let is_hosting =
        has_hosting && super::super::super::records::fields::record_string(&fields[10], "native-hosting")? == "true";
    Ok((startup_ref, is_hosting))
}

pub(super) fn adapter_classes_v2(
    root: &crate::node_state::DirectoryRoot,
    startup: Option<&crate::kernel::NodeStartupReceipt>,
) -> crate::failures::Result<Vec<(String, super::super::super::records::crashes::AdapterCrashClass)>> {
    let startup =
        startup.ok_or_else(|| crate::failures::Failure::invalid_harness("previous startup receipt is unreadable"))?;
    let lock_path =
        crate::node_state::RelativePath::parse(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE)?;
    let has_recorded_hosting = if root.try_exists(&lock_path)? {
        parse_service_lock_v2(&super::super::super::store::storage::read_preserves(root, &lock_path)?)?.1
    } else {
        false
    };
    let is_hosting = has_recorded_hosting
        || root.try_exists(&crate::node_state::RelativePath::parse(
            super::super::super::vocabulary::settings::NATIVE_HOSTING_SELECTOR,
        )?)?;
    let classes: Vec<_> = startup
        .adapters
        .iter()
        .map(|adapter| {
            (
                adapter.name.clone(),
                super::super::super::records::crashes::adapter_crash_class(&adapter.name, is_hosting),
            )
        })
        .collect();
    debug_assert_eq!(classes.len(), startup.adapters.len());
    debug_assert!(!startup.receipt_ref.is_empty());
    Ok(classes)
}

pub(super) fn adapter_check_v2(
    classes: &[(String, super::super::super::records::crashes::AdapterCrashClass)],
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

pub(super) fn write_classified_v2_restart_health(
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
        index_receipt_refs: &super::super::super::store::storage::index_receipt_refs(root)?,
        head_refs: &head_refs,
        open_job_refs: &[],
        replay_is_eligible: false,
        diagnostics: &[],
    })?;
    super::super::super::store::storage::publish_preserves(
        root,
        &super::super::super::store::storage::fixed_node_path(super::super::super::vocabulary::settings::HEALTH_FILE)?,
        &value,
    )
}
