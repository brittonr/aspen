## ADDED Requirements

### Requirement: Continuous event-driven daemon supports versioned classify-v2 WAL reconciliation while leaving legacy classify unchanged
r[molten.node.unclean_run_classification_v2] Legacy `--unclean-restart deny` and `--unclean-restart classify` (`node-unclean-run-classification-v1`, as specified in the unchanged accepted `An unclean prior run is classified with a receipt` requirement and its scenarios) MUST remain completely unchanged. For the continuous event-driven daemon profile, an explicit versioned `--unclean-restart classify-v2` mode MUST gather evidence from the state root only, MUST reconcile ONLY cleanly checksummed, durably committed local Redb/WAL intents (node metadata, Raft log/hard-state, local dataspace checkpoints), MUST project any persisted pre-effect external intent lacking a terminal completion receipt strictly as `Uncertain` without silent replay, MUST write and import `node-unclean-run-classification-v2`, retire the checked service lock, and write a non-replay-eligible restart health receipt bound to it, MUST fail closed into quarantine (writing only a denial receipt and keeping the lock) on any corrupt/truncated Redb/WAL frame, startup/current-run binding mismatch, tampered startup receipt, or unknown adapter crash class, and MUST NOT write a shutdown receipt on any path.

#### Scenario: Classify-v2 reconciles committed continuous-daemon WAL intents and projects interrupted external effects as Uncertain
- GIVEN a continuous event-driven node stopped via `SIGKILL` with cleanly committed Redb/WAL intents and one interrupted pre-effect external intent lacking a terminal completion receipt
- WHEN restarted under `--unclean-restart classify-v2`
- THEN `classify-v2` replays committed local intents, projects the interrupted external effect strictly as `Uncertain`, writes and imports `node-unclean-run-classification-v2`, retires the lock, writes a non-replay-eligible restart health receipt without writing a shutdown receipt, and resumes serving.

#### Scenario: Corrupt WAL or startup mismatch enters fail-closed quarantine under classify-v2
- GIVEN an uncleanly stopped node with a planted corrupt/truncated Redb/WAL record, startup/current-run mismatch, or adapter of unknown crash class
- WHEN `--unclean-restart classify-v2` runs
- THEN it writes only a denial receipt, retains the lock, and transitions into fail-closed quarantine without silent recovery.

### Requirement: Event-driven long-running node daemon meets paced I/O budgets while preserving bounded-run mode separately
r[molten.node_runtime.event_driven_daemon_and_wal_recovery] `molten node serve` (`crates/molten-runtime-shell/src/node/`) MUST provide a continuous event-driven long-running daemon mode owning one shared extensible native `iroh::protocol::Router` mounting ONLY currently implemented and admitted handlers using their exact wire ALPN constants (`molten/mesh-pool/2`, `/iroh-bytes/4`, and `/iroh-gossip/1` with plaintext peer-data and stock `GossipAddressLookup` suppressed; downstream changes register `molten/fabric-wit-rpc/1` in C4 and `molten/observe/1` in C6—unimplemented ALPNs MUST NOT be advertised) alongside Multi-Raft groups, federated dataspace, membership/placement, and supervised system extensions without exiting on `--max-ticks`, while preserving the legacy bounded `--max-ticks` run and idle-pacing contract under explicit bounded-run mode. Steady-state idle writes in continuous daemon mode MUST meet or beat the current paced baseline (`docs/nixos-service-module.md:63-79`: <=0.5 KiB/s new state and <=4 MiB/60 s VM process-write gate measured like-for-like).

#### Scenario: Continuous event-driven daemon runs past legacy tick bounds within paced write budgets
- GIVEN a live `molten node serve` daemon running in continuous mode with no client workload
- WHEN observed across intervals exceeding the legacy tick window
- THEN it continues serving without exiting and its measured device/process writes remain within the paced <=0.5 KiB/s new-state and <=4 MiB/60 s VM process-write gates.

#### Scenario: Bounded-run mode preserves existing max-ticks and idle-pacing behavior
- GIVEN `molten node serve` invoked in explicit bounded-run mode with `--max-ticks`
- WHEN it completes or ends early and idle
- THEN it preserves the existing bounded-run receipt and minimum tick-interval pacing contract unchanged.
