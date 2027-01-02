//! Bounded, paced service ticks: heartbeat, ingress delivery, loop processing and idle waits.

/// The diagnostic of a run ended by the stop marker; it does not make the run's decision deny.
pub(in super::super) const STOP_MARKER_OBSERVED: &str = "node control service stop marker observed";

pub(in super::super) fn run_service_ticks(
    input: super::super::ops::serving::ServiceTickInput<'_>,
) -> crate::failures::Result<super::super::ops::serving::ServiceRunParts> {
    let mut run = super::super::ops::serving::ServiceRunParts {
        heartbeat_receipt_refs: Vec::with_capacity(input.tick_cap),
        ingress_receipt_refs: Vec::with_capacity(input.event_cap),
        loop_receipt_refs: Vec::with_capacity(input.tick_cap),
        processed_request_refs: Vec::with_capacity(input.event_cap),
        diagnostics: Vec::with_capacity(input.tick_cap.saturating_mul(2)),
        ticks: 0,
        has_stopped: false,
        undelivered_ingress_refs: Vec::new(),
    };

    for tick in 0..input.max_ticks {
        if note_stop_marker(&input, &mut run) {
            break;
        }
        let started_ms = input.wait.now_ms();
        let work_before = work_count(&run);
        run.ticks = tick.saturating_add(1);
        if run_service_tick(&input, &mut run, tick)? {
            break;
        }
        if pace_after_tick(&input, &mut run, started_ms, work_before) {
            break;
        }
    }
    if !run.has_stopped {
        match has_pending_service_work(input.state_root, input.topic, &[]) {
            Ok(true) => run.diagnostics.push("node control service reached max ticks with pending work".to_string()),
            Ok(false) => {}
            Err(error) => run.diagnostics.push(format!("node control service pending-work scan failed: {error}")),
        }
    }
    debug_assert!(run.ticks <= input.max_ticks);
    debug_assert!(run.heartbeat_receipt_refs.len() as u64 <= run.ticks);
    Ok(run)
}

fn work_count(run: &super::super::ops::serving::ServiceRunParts) -> usize {
    run.ingress_receipt_refs.len().saturating_add(run.processed_request_refs.len())
}

/// Ends the run at a tick boundary when the stop marker is present.
// r[impl molten.node.control_service_pacing]
// r[impl molten.node.nixos_service_lifecycle]
fn note_stop_marker(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
) -> bool {
    match super::super::ops::pacing::stop_marker_present(input) {
        Ok(true) => {
            note_stop(run);
            true
        }
        Ok(false) => false,
        Err(error) => {
            run.diagnostics.push(format!("node control service stop marker scan failed: {error}"));
            true
        }
    }
}

fn note_stop(run: &mut super::super::ops::serving::ServiceRunParts) {
    run.has_stopped = true;
    run.diagnostics.push(STOP_MARKER_OBSERVED.to_string());
}

/// After an idle tick that is not the last, waits until one interval after the tick started or
/// until work or the stop marker appears. A tick that did work does not wait. Returns whether the
/// run ends.
// r[impl molten.node.control_service_pacing]
fn pace_after_tick(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
    started_ms: u64,
    work_before: usize,
) -> bool {
    if work_count(run) != work_before || run.ticks >= input.max_ticks {
        return false;
    }
    let deadline_ms = started_ms.saturating_add(input.tick_interval_ms);
    match super::super::ops::pacing::wait_for_work(input, deadline_ms, &run.undelivered_ingress_refs) {
        Ok(super::super::ops::pacing::WaitEnd::Stop) => {
            note_stop(run);
            true
        }
        Ok(super::super::ops::pacing::WaitEnd::Work | super::super::ops::pacing::WaitEnd::Deadline) => false,
        Err(error) => {
            run.diagnostics.push(format!("node control service idle wait failed: {error}"));
            true
        }
    }
}

fn run_service_tick(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
    tick: u64,
) -> crate::failures::Result<bool> {
    write_service_heartbeat(input, run, tick)?;
    if deliver_service_ingress(input, run)? {
        return Ok(true);
    }
    process_service_loop(input, run)
}

fn write_service_heartbeat(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
    tick: u64,
) -> crate::failures::Result<()> {
    let heartbeat_value = super::super::stamping::services::service_heartbeat_receipt_value(
        &super::super::stamping::services::ServiceHeartbeatValueInput {
            startup_receipt_ref: input.startup_receipt_ref,
            service_lock_ref: input.service_lock_ref,
            tick,
            tick_interval_ms: input.tick_interval_ms,
            delivered_count: run.ingress_receipt_refs.len() as u64,
            processed_count: run.processed_request_refs.len() as u64,
            diagnostics: &run.diagnostics,
        },
    )?;
    let heartbeat_ref = crate::codec::canonical_hash(&heartbeat_value)?;
    super::super::store::storage::write_preserves(
        input.state_root,
        &super::super::store::paths::control_service_heartbeat_path(&heartbeat_ref)?,
        &heartbeat_value,
    )?;
    super::super::store::storage::import_artifact(input.state_root, &heartbeat_value)?;
    debug_assert!(!heartbeat_ref.is_empty());
    debug_assert!(tick < input.max_ticks);
    run.heartbeat_receipt_refs.push(heartbeat_ref);
    Ok(())
}

fn deliver_service_ingress(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
) -> crate::failures::Result<bool> {
    let envelope_refs = match pending_ingress_envelope_refs(input.state_root, input.topic) {
        Ok(envelope_refs) => envelope_refs,
        Err(error) => {
            run.diagnostics.push(format!("node control service ingress scan failed: {error}"));
            return Ok(true);
        }
    };
    let mut undelivered = Vec::with_capacity(envelope_refs.len());
    for envelope_ref in envelope_refs {
        let delivered = match super::super::checks::delivery::deliver_control_ingress_with_root(
            input.state_root,
            super::super::checks::delivery::IngressEnvelopeTarget {
                topic: input.topic,
                envelope_ref: &envelope_ref,
            },
            None,
        ) {
            Ok(delivered) => delivered,
            Err(error) => {
                // Report a failing envelope once while it keeps failing on consecutive ticks.
                if !run.undelivered_ingress_refs.contains(&envelope_ref) {
                    run.diagnostics
                        .push(format!("node control service ingress delivery {envelope_ref} failed: {error}"));
                }
                undelivered.push(envelope_ref);
                continue;
            }
        };
        let receipt = super::super::ops::draining::ingress_receipt_decision(&delivered.ingress_receipt_value)?;
        if receipt != "pass" {
            run.diagnostics
                .push(format!("node control service ingress {} decision {}", delivered.envelope_ref, receipt));
        }
        run.ingress_receipt_refs.push(delivered.ingress_receipt_ref);
    }
    // An envelope that failed this tick stays pending; idle waits do not wake for it again.
    run.undelivered_ingress_refs = undelivered;
    debug_assert!(!input.topic.is_empty());
    debug_assert!(
        run.undelivered_ingress_refs.len() <= super::super::vocabulary::settings::MAX_PENDING_CONTROL_REQUESTS
    );
    Ok(false)
}

fn process_service_loop(
    input: &super::super::ops::serving::ServiceTickInput<'_>,
    run: &mut super::super::ops::serving::ServiceRunParts,
) -> crate::failures::Result<bool> {
    let lock_path = crate::node_state::RelativePath::parse(super::super::vocabulary::settings::CONTROL_LOCK_FILE)?;
    if !input.state_root.try_exists(&lock_path)? {
        super::super::store::tracking::note_service_shutdown_observation(input, run);
        return Ok(true);
    }
    let loop_run = match super::super::lifecycle::submission::run_control_loop_with_root(
        input.state_root,
        input.max_requests_per_tick,
    ) {
        Ok(loop_run) => loop_run,
        Err(error) => {
            run.diagnostics.push(format!("node control service loop failed: {error}"));
            return Ok(true);
        }
    };
    run.processed_request_refs.extend(loop_run.processed_request_refs.iter().cloned());
    if loop_run.is_denied {
        run.diagnostics
            .push(format!("node control service loop denied receipt={}", loop_run.loop_receipt_ref));
    }
    run.loop_receipt_refs.push(loop_run.loop_receipt_ref);
    if loop_run.has_stopped {
        run.has_stopped = true;
        return Ok(true);
    }
    if loop_run.is_denied {
        return Ok(true);
    }
    if !input.state_root.try_exists(&lock_path)? {
        super::super::store::tracking::note_service_shutdown_observation(input, run);
        return Ok(true);
    }
    debug_assert!(!loop_run.has_stopped);
    debug_assert!(!loop_run.is_denied);
    Ok(false)
}

fn pending_ingress_envelope_refs(
    state_root: &crate::node_state::DirectoryRoot,
    topic_name: &str,
) -> crate::failures::Result<Vec<String>> {
    let ingress = state_root.control_ingress()?;
    let topic = ingress.open_subdir(&crate::node_state::RelativePath::parse(topic_name)?)?;
    let entries = topic.list_entries()?;
    if entries.len() > super::super::vocabulary::settings::MAX_PENDING_CONTROL_REQUESTS {
        return Err(crate::failures::Failure::invalid_harness("node control ingress pending envelope bound exceeded"));
    }
    let mut envelope_refs = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.kind != crate::node_state::EntryKind::RegularFile {
            continue;
        }
        let bytes = topic.read_entry(&entry, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?;
        let value = super::super::store::storage::decode_preserves(
            &format_args!("{}/{topic_name}/{}", super::super::vocabulary::settings::CONTROL_INGRESS_DIR, entry.name),
            bytes,
        )?;
        let envelope = super::super::checks::delivery::parse_control_ingress_envelope(&value)?;
        if !state_root.try_exists(&super::super::store::paths::control_ingress_receipt_path(
            &envelope.envelope_ref,
            super::super::store::paths::IngressReceiptPhase::Deliver,
        )?)? {
            envelope_refs.push(envelope.envelope_ref);
        }
    }
    debug_assert!(envelope_refs.len() <= super::super::vocabulary::settings::MAX_PENDING_CONTROL_REQUESTS);
    debug_assert!(!topic_name.is_empty());
    Ok(envelope_refs)
}

/// Whether ingress or a control request is pending, not counting envelopes in `undelivered`, whose
/// delivery already failed and would only fail again.
pub(in super::super) fn has_pending_service_work(
    state_root: &crate::node_state::DirectoryRoot,
    topic: &str,
    undelivered: &[String],
) -> crate::failures::Result<bool> {
    if pending_ingress_envelope_refs(state_root, topic)?
        .iter()
        .any(|envelope_ref| !undelivered.contains(envelope_ref))
    {
        return Ok(true);
    }
    super::super::store::leases::next_pending_control_request(state_root).map(|pending| pending.is_some())
}
