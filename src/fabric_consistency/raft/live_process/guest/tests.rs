//! Native control of the guest contract: three guest-mode processes on distinct loopback
//! addresses, launched only through explicit environment inputs and separate data directories.
//! This exercises the entry, export and recovery path; it is not a ChaosControl guest run and
//! proves nothing about cross-VM transport or injected faults.

use super::*;
use crate::fabric_consistency::chaoscontrol::conformance::cohort::tests::fixture_input;

const ENTRY: &str = "fabric_consistency::raft::live_process::guest::chaoscontrol_guest_node";
const EXIT_SLACK: std::time::Duration = std::time::Duration::from_secs(45);
const WAIT_POLL: std::time::Duration = std::time::Duration::from_millis(20);

struct GuestProcess {
    child: std::process::Child,
    stdout: std::path::PathBuf,
}

impl Drop for GuestProcess {
    fn drop(&mut self) {
        let _kill = self.child.kill();
        let _wait = self.child.wait();
    }
}

struct Cohort {
    root: crate::test_support::ProcessWorkspace,
    input: GuestInput,
    input_path: std::path::PathBuf,
    /// The guests' addresses stay claimed for the cohort's life, across every guest restart.
    _ports: crate::test_loopback::PortClaims,
}

impl Cohort {
    fn new(label: &str) -> Self {
        let root = crate::test_support::process_workspace(label).expect("cohort workspace");
        let (ports, claims) =
            crate::test_loopback::claim_ports(std::net::Ipv4Addr::LOCALHOST, 3).expect("claimed ports");
        let addresses = <[u16; 3]>::try_from(ports)
            .expect("three claimed ports")
            .map(|port| std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, port)));
        let mut input = fixture_input(addresses);
        // Unoptimized test builds on a shared host need slow ticks for stable leadership. A 500 ms
        // tick gives a 2 s send bound and 5.5-11 s election timeouts, so a recovering cohort, which
        // waits out one election timeout, still elects and commits within the run.
        input.tick_millis = 500;
        input.run_millis = 25_000;
        let input_path = root.join("cohort.json");
        std::fs::write(&input_path, serde_json::to_vec(&input).expect("input JSON")).expect("input file");
        for guest_id in 0..3 {
            std::fs::create_dir_all(root.join(format!("data-{guest_id}"))).expect("guest data directory");
        }
        Self {
            root,
            input,
            input_path,
            _ports: claims,
        }
    }

    fn spawn(&self, guest_id: u32, mode: GuestMode, first_sequence: u64, run: &str) -> GuestProcess {
        let stdout = self.root.join(format!("guest-{guest_id}-{run}.out"));
        let stderr = std::fs::File::create(self.root.join(format!("guest-{guest_id}-{run}.err"))).expect("stderr");
        let child = std::process::Command::new(std::env::current_exe().expect("test executable"))
            .args(["--exact", ENTRY, "--nocapture", "--test-threads=1"])
            .env(GUEST_INPUT_ENV, &self.input_path)
            .env(GUEST_ID_ENV, guest_id.to_string())
            .env(GUEST_MODE_ENV, mode.as_str())
            .env(GUEST_DATA_ENV, self.root.join(format!("data-{guest_id}")))
            .env(GUEST_FIRST_SEQUENCE_ENV, first_sequence.to_string())
            .stdout(std::fs::File::create(&stdout).expect("stdout"))
            .stderr(stderr)
            .spawn()
            .expect("guest process");
        GuestProcess { child, stdout }
    }

    fn run_all(&self, mode: GuestMode, first_sequence: u64, run: &str) -> Vec<(i32, Vec<GuestRecord>)> {
        let processes = (0..3).map(|guest_id| self.spawn(guest_id, mode, first_sequence, run)).collect::<Vec<_>>();
        processes.into_iter().map(|process| self.finish(process)).collect()
    }

    fn finish(&self, mut process: GuestProcess) -> (i32, Vec<GuestRecord>) {
        let limit = std::time::Duration::from_millis(self.input.run_millis) + EXIT_SLACK;
        let started = std::time::Instant::now();
        let status = loop {
            if let Some(status) = process.child.try_wait().expect("guest status") {
                break status;
            }
            assert!(started.elapsed() < limit, "guest exceeded its bounded run");
            std::thread::sleep(WAIT_POLL);
        };
        let output = std::fs::read_to_string(&process.stdout).expect("guest stdout");
        let records = output.lines().filter_map(|line| decode_record(line).expect("guest record line")).collect();
        let code = status.code().expect("guest exit code");
        if code != GUEST_EXIT_COMPLETE {
            let stderr = std::fs::read_to_string(process.stdout.with_extension("err")).unwrap_or_default();
            eprintln!("guest exited {code}; stderr:\n{stderr}");
        }
        (code, records)
    }
}

fn observations(records: &[GuestRecord]) -> Vec<(u64, String)> {
    records
        .iter()
        .filter_map(|record| match record {
            GuestRecord::Observation { envelope, apply } => {
                Some((envelope.source_sequence, apply.chain.digest.clone()))
            }
            _ => None,
        })
        .collect()
}

/// A compact record trail for failure messages: profiles and observation bodies omitted.
fn trail(records: &[GuestRecord]) -> Vec<String> {
    records
        .iter()
        .map(|record| match record {
            GuestRecord::Ready { mode, .. } => format!("ready({mode})"),
            GuestRecord::Observation { envelope, .. } => format!("observation({})", envelope.source_sequence),
            other => format!("{other:?}"),
        })
        .collect()
}

/// Check every guest completed and exported `exports` observations from `first_sequence` on, and
/// return each guest's exported chain digests.
fn assert_run(
    cohort: &Cohort,
    runs: &[(i32, Vec<GuestRecord>)],
    first_sequence: u64,
    exports: u64,
) -> Vec<Vec<String>> {
    let group_ref = crate::fabric_consistency::raft::tests::active_group().binding_ref;
    let scheduler_ref = crate::fabric_consistency::raft::tests::test_ref("guest-test-scheduler");
    let trails = runs.iter().map(|(status, records)| (status, trail(records))).collect::<Vec<_>>();
    let mut chains = Vec::new();
    for (guest_id, (status, records)) in (0_u32..).zip(runs) {
        assert_eq!(*status, GUEST_EXIT_COMPLETE, "guest {guest_id}; cohort trails: {trails:#?}");
        let Some(GuestRecord::Ready {
            profile,
            guest_id: ready_id,
            ..
        }) = records.first()
        else {
            panic!("guest {guest_id} must emit ready first");
        };
        assert_eq!(profile, &cohort.input.protocol);
        assert_eq!(*ready_id, guest_id);
        for record in records.iter().filter(|record| matches!(record, GuestRecord::Observation { .. })) {
            validate_guest_observation(&cohort.input, &group_ref, &scheduler_ref, record).expect("guest observation");
        }
        let exported = observations(records);
        let sequences = exported.iter().map(|(sequence, _digest)| *sequence).collect::<Vec<_>>();
        assert_eq!(sequences, (first_sequence..first_sequence + exports).collect::<Vec<_>>());
        let Some(GuestRecord::Terminal {
            status,
            exported: count,
            dropped,
            listener_cleanup,
            ..
        }) = records.last()
        else {
            panic!("guest {guest_id} must end with terminal");
        };
        assert_eq!((status.as_str(), *count, *dropped), ("complete", exports, 0));
        assert_eq!(listener_cleanup, "clean");
        chains.push(exported.into_iter().map(|(_sequence, digest)| digest).collect());
    }
    chains
}

fn has_record(runs: &[(i32, Vec<GuestRecord>)], matches: fn(&GuestRecord) -> bool) -> bool {
    runs.iter().any(|(_status, records)| records.iter().any(matches))
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn unicast_members_get_capabilities_admitted_for_exactly_their_own_address() {
    let unicast = |host: u8, port: u16| std::net::SocketAddr::from(([10, 0, 0, host], port));
    let input = fixture_input([unicast(1, 7_400), unicast(2, 7_400), unicast(3, 7_400)]);
    let member = &input.members[1];
    let listener = listener_capability(member).expect("listener capability");
    let dialer = dialer_capability(member).expect("dialer capability");
    assert!(listener.permits_listener_bind(unicast(2, 7_400)));
    assert!(!listener.permits_listener_bind(unicast(3, 7_400)));
    assert!(dialer.permits_client_bind(unicast(2, 0)));
    assert!(!dialer.permits_client_bind(unicast(1, 0)));
    assert_ne!(listener.public_endpoint_identity(), dialer.public_endpoint_identity());
    let loopback = fixture_input([1_u16, 2, 3].map(|port| std::net::SocketAddr::from(([127, 0, 0, 1], 7_400 + port))));
    let loopback_listener = listener_capability(&loopback.members[1]).expect("loopback listener capability");
    assert!(!loopback_listener.permits_listener_bind(unicast(2, 7_400)), "loopback members stay loopback-only");
}

#[test]
fn empty_handler_state_is_the_admitted_initial_state() {
    let handler = crate::fabric_consistency::raft::live_cluster::ApplicationHandler::default();
    assert_eq!(handler.state_ref(), guest_initial_state_ref().expect("initial state"));
}

// r[verify molten.testing.chaoscontrol_smr_profile]
// r[verify molten.chaoscontrol_client.guest_boundary]
#[test]
fn guest_entry_cohort_commits_exports_and_recovers_from_explicit_inputs() {
    let cohort = Cohort::new("chaoscontrol-guest-cohort");
    let fresh = cohort.run_all(GuestMode::Fresh, 1, "fresh");
    let fresh_chains = assert_run(&cohort, &fresh, 1, 2);
    assert!(fresh_chains.windows(2).all(|pair| pair[0] == pair[1]), "replicas disagree: {fresh_chains:?}");
    assert!(has_record(&fresh, |record| matches!(record, GuestRecord::Leader { .. })));
    assert!(has_record(&fresh, |record| matches!(record, GuestRecord::Read { .. })));

    let (status, records) = cohort.finish(cohort.spawn(2, GuestMode::Fresh, 1, "refresh"));
    assert_eq!(status, GUEST_EXIT_REJECTED, "fresh start over retained state must reject: {records:?}");
    assert!(records.is_empty());

    // Every command was exported before the restart (next sequence 3): the replayed prefix is not
    // exported again, so the recovered replica never repeats an older command index.
    let recovered = cohort.run_all(GuestMode::Recover, 3, "recover");
    let recovered_chains = assert_run(&cohort, &recovered, 3, 0);
    assert!(recovered_chains.iter().all(Vec::is_empty), "replayed commands re-exported: {recovered_chains:?}");
    // Only one command was exported before the restart (next sequence 2): the replayed command that
    // was never exported is, and it continues the identical fresh chain.
    let resumed = cohort.run_all(GuestMode::Recover, 2, "resume");
    let resumed_chains = assert_run(&cohort, &resumed, 2, 1);
    let fresh_tails = fresh_chains.iter().map(|chain| chain[1..].to_vec()).collect::<Vec<_>>();
    assert_eq!(resumed_chains, fresh_tails, "recovery resumes the identical committed chain");
    assert!(has_record(&recovered, |record| matches!(record, GuestRecord::Read { .. })));
    for (_status, records) in &recovered {
        assert!(records.iter().any(|record| matches!(record, GuestRecord::Reopen { .. })));
        assert!(records.iter().any(|record| matches!(record, GuestRecord::Horizon { .. })));
    }
}

/// Teardown smoke test for `try_close_node` and the terminal record, not a leak regression test:
/// guest 0 reaches a cancelled counted session only if a kill lands inside its millisecond-scale
/// exchange with a peer. The deterministic leak regressions are in `raft/iroh/tests/teardown.rs`.
// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn guest_teardown_smoke_after_its_peers_are_killed_records_cleanup_without_panicking() {
    let cohort = Cohort::new("chaoscontrol-guest-peers-gone");
    let mut processes = (0..3).map(|guest_id| cohort.spawn(guest_id, GuestMode::Fresh, 1, "fresh")).collect::<Vec<_>>();
    let started = std::time::Instant::now();
    let committed = std::time::Duration::from_millis(cohort.input.run_millis) / 2;
    while started.elapsed() < committed {
        let output = std::fs::read_to_string(&processes[0].stdout).unwrap_or_default();
        if output.lines().filter(|line| line.contains("\"record\":\"observation\"")).count() >= 2 {
            break;
        }
        std::thread::sleep(WAIT_POLL);
    }
    for peer in processes.iter_mut().skip(1) {
        peer.child.kill().expect("kill peer guest");
        let _status = peer.child.wait();
    }
    let survivor = processes.remove(0);
    let (status, records) = cohort.finish(survivor);
    assert!([GUEST_EXIT_COMPLETE, GUEST_EXIT_INCOMPLETE].contains(&status), "{:#?}", trail(&records));
    let Some(GuestRecord::Terminal {
        listener_cleanup,
        abandoned_sessions,
        ..
    }) = records.last()
    else {
        panic!("the surviving guest must end with terminal: {:#?}", trail(&records));
    };
    assert_eq!(listener_cleanup, "clean");
    assert!(*abandoned_sessions <= 1, "shutdown cancels at most one in-flight session: {abandoned_sessions}");
}

// r[verify molten.testing.chaoscontrol_smr_profile]
#[test]
fn guest_entry_rejects_recovery_without_state_and_unknown_guests() {
    let cohort = Cohort::new("chaoscontrol-guest-rejections");
    let (status, records) = cohort.finish(cohort.spawn(1, GuestMode::Recover, 1, "empty-recover"));
    assert_eq!(status, GUEST_EXIT_REJECTED, "{records:?}");
    let (status, records) = cohort.finish(cohort.spawn(7, GuestMode::Fresh, 1, "unknown"));
    assert_eq!(status, GUEST_EXIT_REJECTED, "{records:?}");
    assert!(records.is_empty());
}
