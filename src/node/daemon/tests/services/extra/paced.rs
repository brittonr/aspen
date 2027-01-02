//! Paced control-service ticks under an injected clock: idle waits, early wake-ups, the stop
//! marker, interval admission, receipt binding and idle write volume.

const INTERVAL_MS: u64 = 1_000;

fn state_root(root: &std::path::Path) -> crate::node_state::DirectoryRoot {
    crate::node_state::DirectoryRoot::open(root).expect("open node state root")
}

fn heartbeat_interval(root: &std::path::Path, heartbeat_ref: &str) -> String {
    let path =
        super::super::super::store::paths::control_service_heartbeat_path(heartbeat_ref).expect("heartbeat path");
    let value = super::super::super::store::storage::read_preserves(&state_root(root), &path).expect("read heartbeat");
    let fields = value
        .collect_simple_record("node-control-service-heartbeat-receipt-v1", Some(10))
        .expect("interval-bound heartbeat");
    super::super::super::records::fields::record_string(&fields[7], "tick-interval-ms").expect("heartbeat interval")
}

fn run_receipt_interval(value: &preserves::IOValue) -> String {
    let fields = value
        .collect_simple_record("node-control-service-run-receipt-v1", Some(18))
        .expect("interval-bound run");
    super::super::super::records::fields::record_string(&fields[15], "tick-interval-ms").expect("run interval")
}

fn receipt_text(served: &super::super::super::vocabulary::outcomes::ControlServe) -> String {
    crate::codec::to_text(&served.service_receipt_value).expect("service receipt text")
}

#[test]
fn idle_run_sleeps_one_interval_between_ticks_and_binds_it() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-idle",
        node_id: "node:paced-idle",
    });
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 4,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("idle serve");
    assert_eq!(served.decision, "pass", "{}", receipt_text(&served));
    assert_eq!(served.ticks, 4);
    assert_eq!(clock.slept(), 3 * INTERVAL_MS);
    assert_eq!(clock.now(), 3 * INTERVAL_MS);
    assert_eq!(clock.sleep_count(), 3 * INTERVAL_MS / super::super::super::ops::pacing::POLL_MS);
    assert_eq!(served.heartbeat_receipt_refs.len(), 4);
    for heartbeat_ref in &served.heartbeat_receipt_refs {
        assert_eq!(heartbeat_interval(&root, heartbeat_ref), "1000");
    }
    assert_eq!(run_receipt_interval(&served.service_receipt_value), "1000");
}

#[test]
fn tick_that_did_work_does_not_wait() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-busy",
        node_id: "node:paced-busy",
    });
    let status = super::super::super::lifecycle::running::status_request().expect("status request");
    super::super::super::lifecycle::submission::submit_control_request(
        &super::super::super::vocabulary::requests::ControlSubmitInput {
            state_root: &root,
            request_value: &status.value,
        },
    )
    .expect("submit status");
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 2,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("busy serve");
    assert_eq!(served.processed_request_refs.len(), 1);
    assert_eq!(served.ticks, 2);
    assert_eq!(clock.slept(), 0, "the processing tick and the last tick never wait");
}

#[test]
fn ingress_dropped_during_a_wait_is_delivered_on_the_next_tick() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-ingress",
        node_id: "node:service-ingress",
    });
    let clock = super::super::support::clock::ManualWait::new();
    let drop_ms = 250;
    let ingress_root = root.clone();
    clock.at(drop_ms, move || super::super::services::loopbacks::publish_status_ingress(&ingress_root));
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 2,
            tick_interval_ms: 5_000,
        }),
        &clock,
    )
    .expect("ingress serve");
    assert_eq!(served.ticks, 2);
    assert_eq!(served.ingress_receipt_refs.len(), 1);
    assert_eq!(served.processed_request_refs.len(), 1);
    let latency_ms = clock.now() - drop_ms;
    assert!(latency_ms < super::super::super::ops::pacing::POLL_MS, "delivered {latency_ms} ms after the drop");
}

#[test]
fn undeliverable_ingress_does_not_wake_idle_waits() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-undeliverable",
        node_id: "node:service-ingress",
    });
    super::super::services::loopbacks::publish_status_ingress(&root);
    // An envelope filed under a name other than its ref is listed as pending but cannot be delivered.
    let topic = root
        .join(super::super::super::vocabulary::settings::CONTROL_INGRESS_DIR)
        .join(super::super::super::vocabulary::settings::DEFAULT_CONTROL_INGRESS_TOPIC);
    let envelope = std::fs::read_dir(&topic).expect("ingress topic").flatten().next().expect("published envelope");
    std::fs::rename(envelope.path(), topic.join("misplaced.envelope.preserves")).expect("misfile envelope");
    let clock = super::super::support::clock::ManualWait::new();
    let served = super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: 3,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("serve with undeliverable ingress");
    assert_eq!(served.ticks, 3);
    assert!(served.ingress_receipt_refs.is_empty());
    assert_eq!(clock.now(), 2 * INTERVAL_MS, "a failing envelope does not end idle waits early");
    assert_eq!(receipt_text(&served).matches("ingress delivery").count(), 1, "the failure is reported once");
}

#[test]
fn stop_marker_during_a_wait_ends_the_run_without_another_heartbeat() {
    // r[verify molten.node.control_service_pacing]
    // r[verify molten.node.nixos_service_lifecycle]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-stop",
        node_id: "node:paced-stop",
    });
    let clock = super::super::support::clock::ManualWait::new();
    let marker_root = root.clone();
    clock.at(300, move || std::fs::write(marker_root.join("stop"), b"").expect("create stop marker"));
    let mut input = super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
        max_ticks: 5,
        tick_interval_ms: INTERVAL_MS,
    });
    input.stop_marker = Some("stop");
    let served = super::super::support::clock::serve_paced(&input, &clock).expect("stopped serve");
    assert!(served.has_stopped);
    assert_eq!(served.decision, "pass", "an orderly stop at the marker is not a denial");
    assert_eq!(served.ticks, 1);
    assert_eq!(served.heartbeat_receipt_refs.len(), 1);
    assert_eq!(clock.now(), 300);
    assert!(receipt_text(&served).contains("node control service stop marker observed"));
    assert!(!root.join(super::super::super::vocabulary::settings::CONTROL_SERVICE_LOCK_FILE).exists());

    let again = super::super::support::clock::serve_paced(&input, &super::super::support::clock::ManualWait::new())
        .expect("marked serve");
    assert!(again.has_stopped);
    assert_eq!(again.ticks, 0, "a marker present at start ends the run before its first heartbeat");
    assert!(again.heartbeat_receipt_refs.is_empty());
}

#[test]
fn out_of_range_interval_or_bad_marker_is_refused_before_any_effect() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-refused",
        node_id: "node:paced-refused",
    });
    let before = super::super::support::snapshots::root_files(&root);
    for interval in [0, 60_001] {
        let error = super::super::super::ops::serving::serve_control(&super::super::support::clock::serve_input(
            &root,
            super::super::support::clock::ServeTiming {
                max_ticks: 1,
                tick_interval_ms: interval,
            },
        ))
        .expect_err("interval refused");
        assert!(error.to_string().contains("tick interval"), "{error}");
    }
    let mut input = super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
        max_ticks: 1,
        tick_interval_ms: INTERVAL_MS,
    });
    input.stop_marker = Some("../stop");
    super::super::super::ops::serving::serve_control(&input).expect_err("escaping marker refused");
    assert_eq!(super::super::support::snapshots::root_files(&root), before);

    for interval in [1, 60_000] {
        let served = super::super::support::clock::serve_paced(
            &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
                max_ticks: 1,
                tick_interval_ms: interval,
            }),
            &super::super::support::clock::ManualWait::new(),
        )
        .expect("bounds admitted");
        assert_eq!(run_receipt_interval(&served.service_receipt_value), interval.to_string());
    }
}

#[test]
fn runs_differing_only_in_interval_have_distinct_receipts() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-receipts",
        node_id: "node:paced-receipts",
    });
    let serve = |interval| {
        super::super::support::clock::serve_paced(
            &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
                max_ticks: 1,
                tick_interval_ms: interval,
            }),
            &super::super::support::clock::ManualWait::new(),
        )
        .expect("serve")
    };
    let first = serve(INTERVAL_MS);
    let slower = serve(2 * INTERVAL_MS);
    let repeat = serve(INTERVAL_MS);
    assert_ne!(first.service_receipt_ref, slower.service_receipt_ref);
    assert_ne!(first.service_lock_ref, slower.service_lock_ref, "the interval is in the supervisor run key");
    assert_eq!(first.service_receipt_ref, repeat.service_receipt_ref);
}

#[test]
fn idle_ticks_write_a_bounded_volume() {
    // r[verify molten.node.control_service_pacing]
    let root = super::super::stages::mailbox::initialized_control_root(super::super::RootIdentity {
        label: "node-paced-volume",
        node_id: "node:paced-volume",
    });
    let ticks = 8;
    let clock = super::super::support::clock::ManualWait::new();
    let previous = std::rc::Rc::new(std::cell::RefCell::new(super::super::support::snapshots::root_files(&root)));
    let written = std::rc::Rc::new(std::cell::Cell::new(0_u64));
    let (hook_root, hook_previous, hook_written) = (root.clone(), previous.clone(), written.clone());
    clock.every_sleep(move || {
        let current = super::super::support::snapshots::root_files(&hook_root);
        hook_written.set(
            hook_written.get() + super::super::support::snapshots::changed_bytes(&hook_previous.borrow(), &current),
        );
        *hook_previous.borrow_mut() = current;
    });
    super::super::support::clock::serve_paced(
        &super::super::support::clock::serve_input(&root, super::super::support::clock::ServeTiming {
            max_ticks: ticks,
            tick_interval_ms: INTERVAL_MS,
        }),
        &clock,
    )
    .expect("idle serve");
    let total = written.get()
        + super::super::support::snapshots::changed_bytes(
            &previous.borrow(),
            &super::super::support::snapshots::root_files(&root),
        );
    let per_tick = total.checked_div(ticks).expect("positive tick count");
    eprintln!("idle control service: {total} new or changed bytes over {ticks} ticks, {per_tick} per tick");
    assert!(per_tick <= 32 * 1024, "{per_tick} bytes per idle tick");
}
