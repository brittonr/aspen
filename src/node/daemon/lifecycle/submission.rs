//! Control request submission, dispatch entry, and the bounded control loop.

pub fn submit_control_request(
    input: &super::super::vocabulary::requests::ControlSubmitInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlSubmit> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    submit_control_request_with_root(&root, input.request_value)
}

pub fn submit_control_request_with_root(
    root: &crate::node_state::DirectoryRoot,
    request_value: &preserves::IOValue,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlSubmit> {
    super::super::store::storage::ensure_state_layout(root)?;
    super::super::ingress::submit(root, request_value)
}

pub fn dispatch_control_request(
    input: &super::super::vocabulary::requests::ControlDispatchInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let request_entry = compatibility_request_entry(input.state_root, input.request_path)?;
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    dispatch_control_request_with_root(&root, request_entry)
}

pub fn dispatch_control_request_entry(
    input: &super::super::vocabulary::requests::ControlDispatchEntryInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    dispatch_control_request_with_root(&root, input.request_entry)
}

fn compatibility_request_entry<'a>(
    state_root: &std::path::Path,
    request_path: Option<&'a std::path::Path>,
) -> crate::failures::Result<Option<&'a str>> {
    let Some(request_path) = request_path else {
        return Ok(None);
    };
    let mut components = request_path.components();
    if let (Some(std::path::Component::Normal(entry)), None) = (components.next(), components.next()) {
        return entry.to_str().map(Some).ok_or_else(|| {
            crate::failures::Failure::invalid_harness("node control compatibility request entry must be UTF-8")
        });
    }

    let relative = request_path.strip_prefix(state_root).map_err(|_| {
        crate::failures::Failure::invalid_harness(
            "node control compatibility request path must name the selected state root inbox",
        )
    })?;
    if relative.parent() != Some(std::path::Path::new(super::super::vocabulary::settings::CONTROL_INBOX_DIR)) {
        return Err(crate::failures::Failure::invalid_harness(
            "node control compatibility request path must name the selected state root inbox",
        ));
    }
    let entry = relative.file_name().and_then(std::ffi::OsStr::to_str).ok_or_else(|| {
        crate::failures::Failure::invalid_harness("node control compatibility request entry must be UTF-8")
    })?;
    crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_INBOX_DIR)?
        .join_segment(entry)?;
    debug_assert!(!entry.is_empty());
    debug_assert_eq!(
        relative.parent(),
        Some(std::path::Path::new(super::super::vocabulary::settings::CONTROL_INBOX_DIR))
    );
    Ok(Some(entry))
}

pub fn dispatch_control_request_with_root(
    root: &crate::node_state::DirectoryRoot,
    request_entry: Option<&str>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlDispatch> {
    super::super::store::storage::ensure_state_layout(root)?;
    super::super::store::leases::require_active_lock(root)?;
    let pending = match request_entry {
        Some(name) => super::super::store::leases::pending_control_request_by_name(root, name)?,
        None => super::super::store::leases::first_pending_control_request(root)?,
    };
    dispatch_pending_control_request(root, pending).map(|observed| observed.dispatch)
}

pub(in super::super) fn dispatch_pending_control_request(
    root: &crate::node_state::DirectoryRoot,
    pending: super::super::store::leases::PendingControlRequest,
) -> crate::failures::Result<super::super::store::tracking::ObservedControlDispatch> {
    let delivery_root = root.delivery_store()?;
    let mut publication_store = crate::dedupe::PublicationStore::open(&delivery_root)?;
    publication_store.require_healthy()?;
    let inbox = root.control_inbox()?;
    let bytes = inbox.read_entry(&pending.entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
    let observed_ref = crate::codec::content_ref_from_bytes(&bytes);
    if observed_ref != pending.content_ref {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "node control inbox entry {} changed between discovery and dispatch",
            pending.entry.name
        )));
    }
    let text = String::from_utf8(bytes).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!("node control request is not UTF-8: {error}"))
    })?;
    let request_value = crate::codec::parse_text(&text)?;
    let request = crate::kernel::parse_control_request(&request_value)?;
    super::super::store::storage::import_artifact(root, &request_value)?;
    debug_assert_eq!(observed_ref, pending.content_ref);
    debug_assert!(!request.request_ref.is_empty());
    if let Some(prior) = super::super::route::handlers::prior_dispatch_for_request(root, &request)? {
        super::super::ingress::dispatch::complete(root, &request, &mut publication_store)?;
        super::super::store::leases::archive_dispatched_request(root, &pending.entry, &request.value)?;
        super::super::route::handlers::write_dispatch_queue_receipt(root, &request, "duplicate-dispatch")?;
        return Ok(super::super::store::tracking::ObservedControlDispatch {
            dispatch: prior,
            is_duplicate: true,
        });
    }
    super::super::ingress::dispatch::run(root, &request, &mut publication_store, || {
        let dispatch = match request.operation.as_str() {
            "status" => super::super::route::handlers::dispatch_status_request(root, &request)?,
            "shutdown" => super::super::route::handlers::dispatch_shutdown_request(root, &request)?,
            "install" => super::super::route::installs::dispatch_install_request(root, &request)?,
            "run" => super::super::route::launches::dispatch_run_request(root, &request)?,
            "gate" => super::super::route::gating::dispatch_gate_request(root, &request)?,
            other => {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "node control request operation unsupported: {other}"
                )));
            }
        };
        super::super::store::leases::archive_dispatched_request(root, &pending.entry, &request.value)?;
        super::super::route::handlers::write_dispatch_queue_receipt(root, &request, "dispatch")?;
        Ok(super::super::store::tracking::ObservedControlDispatch {
            dispatch,
            is_duplicate: false,
        })
    })
}

pub fn run_control_loop(
    input: &super::super::vocabulary::requests::ControlLoopInput<'_>,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlLoop> {
    super::super::store::storage::validate_state_root(input.state_root)?;
    let root = crate::node_state::DirectoryRoot::open(input.state_root)?;
    run_control_loop_with_root(&root, input.max_requests)
}

struct ControlLoopDrain {
    processed_request_refs: Vec<String>,
    dispatch_receipt_refs: Vec<String>,
    diagnostics: Vec<String>,
    has_stopped: bool,
}

fn drain_control_loop_requests(
    root: &crate::node_state::DirectoryRoot,
    binding: &crate::kernel::NodeRunBinding,
    max_requests: usize,
) -> crate::failures::Result<ControlLoopDrain> {
    let mut processed_request_refs = Vec::with_capacity(max_requests);
    let mut dispatch_receipt_refs = Vec::with_capacity(max_requests);
    let mut diagnostics = Vec::new();
    let mut has_stopped = false;
    let mut has_unresolved = false;
    for _ in 0..max_requests {
        let Some(pending) = super::super::store::leases::next_pending_control_request(root)? else {
            break;
        };
        let observed = dispatch_pending_control_request(root, pending)?;
        let lifecycle = super::super::store::tracking::classify_control_dispatch_run(root, binding, &observed)?;
        processed_request_refs.push(observed.dispatch.request_ref);
        dispatch_receipt_refs.push(observed.dispatch.control_receipt_ref);
        match lifecycle {
            crate::kernel::NodeRunLifecycle::Stopped => {
                has_stopped = true;
                break;
            }
            crate::kernel::NodeRunLifecycle::Active => {}
            crate::kernel::NodeRunLifecycle::Unresolved => {
                has_unresolved = true;
                break;
            }
        }
    }
    if has_unresolved {
        crate::bounded::push(
            &mut diagnostics,
            "node control shutdown has unresolved current-run observations".to_string(),
            2,
            "node control loop diagnostics",
        )?;
    }
    if processed_request_refs.len() == max_requests
        && super::super::store::leases::next_pending_control_request(root)?.is_some()
    {
        diagnostics.push("node control loop reached max requests with pending inbox entries".to_string());
    }
    debug_assert_eq!(processed_request_refs.len(), dispatch_receipt_refs.len());
    debug_assert!(processed_request_refs.len() <= max_requests);
    Ok(ControlLoopDrain {
        processed_request_refs,
        dispatch_receipt_refs,
        diagnostics,
        has_stopped,
    })
}

pub fn run_control_loop_with_root(
    root: &crate::node_state::DirectoryRoot,
    maximum_requests: u64,
) -> crate::failures::Result<super::super::vocabulary::outcomes::ControlLoop> {
    super::super::store::storage::ensure_state_layout(root)?;
    let max_requests = super::super::records::guards::validate_loop_request_limit(maximum_requests)?;
    let binding = super::super::store::leases::require_active_lock(root)?;
    let startup = super::super::store::leases::current_startup_receipt(root)?;
    let lock_value = super::super::store::storage::read_preserves(
        root,
        &super::super::store::storage::fixed_node_path(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?,
    )?;
    let lock_ref = crate::codec::canonical_hash(&lock_value)?;
    let (heartbeat_receipt_ref, heartbeat_value) = super::super::store::tracking::write_control_loop_heartbeat(
        root,
        super::super::store::tracking::HeartbeatRefs {
            startup_receipt_ref: &startup.receipt_ref,
            lock_ref: &lock_ref,
        },
    )?;

    let drain = drain_control_loop_requests(root, &binding, max_requests)?;
    let is_denied = !drain.diagnostics.is_empty();
    let decision = if is_denied { "deny" } else { "pass" };
    let loop_value = super::super::stamping::operations::loop_receipt_value(
        &super::super::stamping::operations::LoopReceiptValueInput {
            decision,
            startup_receipt_ref: &startup.receipt_ref,
            heartbeat_receipt_ref: &heartbeat_receipt_ref,
            max_requests: maximum_requests,
            processed_request_refs: &drain.processed_request_refs,
            dispatch_receipt_refs: &drain.dispatch_receipt_refs,
            has_stopped: drain.has_stopped,
            diagnostics: &drain.diagnostics,
        },
    )?;
    let loop_receipt_ref = crate::codec::canonical_hash(&loop_value)?;
    super::super::store::storage::write_preserves(
        root,
        &super::super::store::paths::control_loop_receipt_path(&loop_receipt_ref)?,
        &loop_value,
    )?;
    super::super::store::storage::import_artifact(root, &loop_value)?;
    debug_assert!(!loop_receipt_ref.is_empty());
    debug_assert_eq!(is_denied, decision == "deny");
    Ok(super::super::vocabulary::outcomes::ControlLoop {
        loop_receipt_ref,
        loop_receipt_value: loop_value,
        heartbeat_receipt_ref,
        heartbeat_receipt_value: heartbeat_value,
        processed_request_refs: drain.processed_request_refs,
        dispatch_receipt_refs: drain.dispatch_receipt_refs,
        has_stopped: drain.has_stopped,
        is_denied,
    })
}
