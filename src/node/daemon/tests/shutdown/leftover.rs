//! Serve runs that return early and idle, other than at the stop marker, are held to one tick
//! interval under an injected clock, so a looping caller cannot restart them at once: a service
//! lock an unclean stop left behind, an unparsable ingress envelope, an unreadable stop marker.

const INTERVAL_MS: u64 = 1_000;

/// A running node whose control-service lock binds an earlier startup, as an R2-era `node stop`
/// that stamped a killed serve run clean left it.
fn foreign_lock_root(identity: super::super::RootIdentity<'_>) -> std::path::PathBuf {
    let root = super::super::stages::mailbox::initialized_control_root(identity);
    let earlier_startup =
        super::super::super::store::storage::local_ref("node-startup", crate::codec::FieldLabel("an earlier run"))
            .expect("startup ref");
    super::super::halt::unclean::write_killed_service_lock(&root, Some(&earlier_startup), false);
    root
}

fn receipt_text(served: &super::super::super::vocabulary::outcomes::ControlServe) -> String {
    crate::codec::to_text(&served.service_receipt_value).expect("service receipt text")
}

fn assert_denied_after(served: &super::super::super::vocabulary::outcomes::ControlServe, ticks: u64) {
    assert_eq!(served.decision, "deny", "{}", receipt_text(served));
    assert_eq!(served.ticks, ticks);
    assert!(!served.has_stopped);
}

#[test]
fn lock_bound_to_another_startup_denies_each_run_after_one_interval() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = foreign_lock_root(super::super::RootIdentity {
        label: "node-held-foreign-lock",
        node_id: "node:unclean",
    });
    let input = super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
        max_ticks: 3600,
        tick_interval_ms: INTERVAL_MS,
    });
    let clock = super::super::support::clock::ManualWait::new();
    let first = super::super::support::clock::serve_paced(&input, &clock).expect("denied serve");
    assert_denied_after(&first, 0);
    assert!(receipt_text(&first).contains("node control service runner already active"));
    assert_eq!(clock.now(), INTERVAL_MS, "the denied run ends one interval after it began");
    assert_eq!(clock.sleep_count(), INTERVAL_MS / super::super::super::ops::pacing::POLL_MS);

    let second = super::super::support::clock::serve_paced(&input, &clock).expect("denied again");
    assert_denied_after(&second, 0);
    let receipt_path =
        super::super::super::store::paths::control_service_run_receipt_path(&first.service_receipt_ref).expect("path");
    let state_root = crate::node_state::DirectoryRoot::open(&root).expect("node state root");
    let written =
        super::super::super::store::storage::read_preserves(&state_root, &receipt_path).expect("deny receipt written");
    assert_eq!(written, second.service_receipt_value);
    assert_eq!(second.service_receipt_ref, first.service_receipt_ref, "a persistent lock denial keeps one receipt");
    assert_eq!(clock.now(), 2 * INTERVAL_MS, "back-to-back denied runs are paced");
    assert!(
        root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists(),
        "the denial keeps the lock"
    );
}

#[test]
fn pending_ingress_does_not_end_a_denied_run_wait() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = foreign_lock_root(super::super::RootIdentity {
        label: "node-held-ingress",
        node_id: "node:service-ingress",
    });
    super::super::services::loopbacks::publish_status_ingress(&root);
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 3600,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("denied serve");
    assert_denied_after(&served, 0);
    assert!(served.ingress_receipt_refs.is_empty());
    assert_eq!(clock.now(), INTERVAL_MS);
}

#[test]
fn unparsable_ingress_envelope_holds_a_run_that_failed_on_its_first_tick() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-held-bad-envelope",
        node_id: "node:held-bad-envelope",
    });
    let topic = root
        .join(super::super::super::vocabulary::settings::CONTROL_INGRESS_DIR)
        .join(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC);
    std::fs::create_dir_all(&topic).expect("ingress topic");
    std::fs::write(topic.join("garbage.envelope.preserves"), b"<not-preserves").expect("write garbage envelope");
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 3600,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("failed serve");
    assert_denied_after(&served, 1);
    assert!(receipt_text(&served).contains("ingress scan failed"));
    assert_eq!(clock.now(), INTERVAL_MS, "a run that failed on its first tick is held to one interval");
}

#[test]
fn a_torn_ingress_envelope_is_named_when_it_ends_the_run() {
    // r[verify molten.node.restart_record_publication]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-torn-envelope",
        node_id: "node:torn-envelope",
    });
    let topic = super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC;
    let directory = root.join(super::super::super::vocabulary::settings::CONTROL_INGRESS_DIR).join(topic);
    std::fs::create_dir_all(&directory).expect("ingress topic");
    std::fs::write(directory.join("torn.envelope.preserves"), b"").expect("tear an envelope");
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 3600,
            tick_interval_ms: INTERVAL_MS,
        }),
        &super::super::support::clock::ManualWait::new(),
    )
    .expect("failed serve");
    assert_denied_after(&served, 1);
    let torn = format!("torn node-state record control/iroh-ingress/{topic}/torn.envelope.preserves: empty (0 bytes)");
    assert!(receipt_text(&served).contains(&torn), "{}", receipt_text(&served));
}

#[test]
fn unreadable_stop_marker_holds_a_run_to_its_interval() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-held-bad-marker",
        node_id: "node:held-bad-marker",
    });
    std::fs::write(root.join("stop"), b"").expect("regular file under the marker path");
    let mut input = super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
        max_ticks: 3600,
        tick_interval_ms: INTERVAL_MS,
    });
    input.stop_marker = Some("stop/inner");
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(&input, &clock).expect("serve with unreadable marker");
    assert_denied_after(&served, 0);
    assert!(receipt_text(&served).contains("stop marker scan failed"));
    assert_eq!(clock.now(), INTERVAL_MS, "an unreadable marker counts as absent");
}

#[test]
fn stop_marker_cuts_a_denied_run_wait_short() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = foreign_lock_root(super::super::RootIdentity {
        label: "node-held-stop",
        node_id: "node:unclean",
    });
    let clock = super::super::support::clock::ManualWait::new();
    let marker_root = root.clone();
    clock.at(300, move || std::fs::write(marker_root.join("stop"), b"").expect("create stop marker"));
    let mut input = super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
        max_ticks: 3600,
        tick_interval_ms: 5 * INTERVAL_MS,
    });
    input.stop_marker = Some("stop");
    let served = super::super::support::clock::serve_paced(&input, &clock).expect("denied serve");
    assert_denied_after(&served, 0);
    assert_eq!(clock.now(), 300, "the marker ends the wait within one poll");
}

#[test]
fn denied_run_does_not_wait_when_the_stop_marker_exists_at_start() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = foreign_lock_root(super::super::RootIdentity {
        label: "node-held-marked",
        node_id: "node:unclean",
    });
    std::fs::write(root.join("stop"), b"").expect("create stop marker");
    let mut input = super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
        max_ticks: 3600,
        tick_interval_ms: INTERVAL_MS,
    });
    input.stop_marker = Some("stop");
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(&input, &clock).expect("denied serve");
    assert_denied_after(&served, 0);
    assert_eq!(clock.now(), 0);
    assert_eq!(clock.sleep_count(), 0);
}

#[test]
fn run_that_ran_all_its_ticks_is_not_held_to_an_interval() {
    // r[verify molten.node.control_service_denied_run_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-held-ticked",
        node_id: "node:held-ticked",
    });
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 1,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("serve");
    assert_eq!(served.decision, "pass", "{}", receipt_text(&served));
    assert_eq!(served.ticks, 1);
    assert_eq!(clock.now(), 0, "a one-tick run never waits");
}
