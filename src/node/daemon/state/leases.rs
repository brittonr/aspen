//! Active node locks, artifact import, and pending control requests.

pub(in super::super) fn current_startup_receipt<Root: super::super::store::storage::NodeStateAuthority + ?Sized>(
    source: &Root,
) -> crate::failures::Result<crate::kernel::NodeStartupReceipt> {
    let root = source.acquire_node_state_root()?;
    let startup_value = super::super::store::storage::read_preserves(
        &root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::STARTUP_FILE)?,
    )?;
    crate::kernel::parse_node_startup_receipt(&startup_value)
}

pub(in super::super) fn write_active_lock(
    root: &crate::node_state::DirectoryRoot,
    startup_receipt_ref: &str,
) -> crate::failures::Result<()> {
    let binding = super::super::store::tracking::begin_node_run_binding(root, startup_receipt_ref)?;
    let lock_value = active_lock_value(root, ActiveLockRefs {
        startup_receipt_ref,
        run_ref: &binding.run_ref,
    })?;
    super::super::store::storage::publish_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?,
        &lock_value,
    )?;
    super::super::store::storage::import_artifact(root, &lock_value)?;
    Ok(())
}

pub(in super::super) fn require_active_lock(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<crate::kernel::NodeRunBinding> {
    let lock_path =
        super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?;
    if !root.try_exists(&lock_path)? {
        return Err(crate::failures::Failure::invalid_harness("node control dispatch requires active node lock"));
    }
    let lock_value = super::super::store::storage::read_preserves(root, &lock_path)?;
    let binding = super::super::store::tracking::current_node_run_binding(root)?;
    let startup = current_startup_receipt(root)?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &binding.startup_receipt_ref,
        expected: &startup.receipt_ref,
        label: "current node run startup",
    })?;
    let run_ref = super::super::store::tracking::active_lock_run_ref(&lock_value, &binding)?;
    super::super::records::guards::validate_member_ref(super::super::records::guards::MemberRefCheck {
        actual: &run_ref,
        expected: &binding.run_ref,
        label: "node lock current run",
    })?;
    debug_assert_eq!(binding.startup_receipt_ref, startup.receipt_ref);
    debug_assert_eq!(run_ref, binding.run_ref);
    Ok(binding)
}

pub(in super::super) fn remove_active_lock(root: &crate::node_state::DirectoryRoot) -> crate::failures::Result<()> {
    let path = super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?;
    if root.try_exists(&path)? {
        root.remove_regular_file(&path)?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(in super::super) struct ActiveLockRefs<'a> {
    pub(in super::super) startup_receipt_ref: &'a str,
    pub(in super::super) run_ref: &'a str,
}

pub(in super::super) fn active_lock_value(
    root: &crate::node_state::DirectoryRoot,
    refs: ActiveLockRefs<'_>,
) -> crate::failures::Result<preserves::IOValue> {
    Ok(crate::codec::record("node-control-lock-v2", vec![
        crate::codec::string(crate::codec::NODE_CONTROL_LOCK_SCHEMA_V2),
        crate::codec::record("state-root", vec![crate::codec::string(
            &super::super::store::storage::state_root_profile_ref(root)?,
        )]),
        crate::codec::record("startup", vec![crate::codec::string(refs.startup_receipt_ref)]),
        crate::codec::record("owner", vec![crate::codec::string(&super::super::store::storage::local_ref(
            "node-control-owner",
            crate::codec::FieldLabel(refs.run_ref),
        )?)]),
        crate::codec::record("profile", vec![crate::codec::string("local-preserves-control-file-v2")]),
        crate::codec::record("checks", vec![crate::codec::sequence(vec![
            crate::codec::record("check", vec![crate::codec::string("startup-bound"), crate::codec::string("pass")]),
            crate::codec::record("check", vec![
                crate::codec::string("not-authority-token"),
                crate::codec::string("pass"),
            ]),
            crate::codec::record("check", vec![
                crate::codec::string("explicit-state-root"),
                crate::codec::string("pass"),
            ]),
        ])]),
        crate::codec::record("run", vec![crate::codec::string(refs.run_ref)]),
    ]))
}

pub(in super::super) struct PendingControlRequest {
    pub(in super::super) entry: crate::node_state::Entry,
    pub(in super::super) content_ref: String,
}

pub(in super::super) fn first_pending_control_request(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<PendingControlRequest> {
    next_pending_control_request(root)?
        .ok_or_else(|| crate::failures::Failure::invalid_harness("node control inbox has no pending requests"))
}

pub(in super::super) fn next_pending_control_request<
    Root: super::super::store::storage::NodeStateAuthority + ?Sized,
>(
    source: &Root,
) -> crate::failures::Result<Option<PendingControlRequest>> {
    let root = source.acquire_node_state_root()?;
    Ok(pending_control_requests(&root)?.into_iter().next())
}

pub(in super::super) fn pending_control_request_by_name(
    root: &crate::node_state::DirectoryRoot,
    name: &str,
) -> crate::failures::Result<PendingControlRequest> {
    crate::node_state::RelativePath::parse("control/inbox")?.join_segment(name)?;
    pending_control_requests(root)?
        .into_iter()
        .find(|request| request.entry.name == name)
        .ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!("node control inbox entry {name} is not pending"))
        })
}

pub(in super::super) fn pending_control_requests(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<Vec<PendingControlRequest>> {
    let inbox = root.control_inbox()?;
    let mut requests = Vec::with_capacity(super::super::vocabulary::settings::MAX_PENDING_CONTROL_REQUESTS);
    for entry in inbox.list_entries()? {
        if entry.kind != crate::node_state::EntryKind::RegularFile
            || !entry.name.ends_with(".preserves")
            || entry.name.contains("receipt")
        {
            continue;
        }
        if requests.len() >= super::super::vocabulary::settings::MAX_PENDING_CONTROL_REQUESTS {
            return Err(crate::failures::Failure::invalid_harness("too many pending node control requests"));
        }
        let bytes = inbox.read_entry(&entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
        requests.push(PendingControlRequest {
            entry,
            content_ref: crate::codec::content_ref_from_bytes(&bytes),
        });
    }
    debug_assert!(requests.len() <= super::super::vocabulary::settings::MAX_PENDING_CONTROL_REQUESTS);
    debug_assert!(requests.iter().all(|req| req.entry.name.ends_with(".preserves")));
    Ok(requests)
}

pub(in super::super) fn archive_dispatched_request(
    root: &crate::node_state::DirectoryRoot,
    request_entry: &crate::node_state::Entry,
    request_value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    let request_ref = crate::codec::canonical_hash(request_value)?;
    let archived = super::super::store::paths::control_outbox_request_path(&request_ref)?;
    super::super::store::storage::write_preserves(root, &archived, request_value)?;
    root.control_inbox()?.remove_entry(request_entry)
}
