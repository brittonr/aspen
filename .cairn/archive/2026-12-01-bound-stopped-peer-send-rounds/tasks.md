## Phase 1: Transport

- [x] [serial] Split the client exchange into `ClientEndpoint::bind` (local endpoint bind with its bounded retry), `BoundClient::dial` (admission, connect, authentication) and `DialedExchange::exchange` (frame and acknowledgement); `exchange_frame` runs the three in sequence (`src/fabric_transport/cross_process/iroh/shell.rs`, `parts/shell/{p002,p006,p007}/body.rs`). r[molten.consensus.raft_unreachable_peer_send_bound]
- [x] [serial] Send rounds through `PeerFanout` (`src/fabric_consistency/raft/iroh/{mod,egress,round}.rs`). r[molten.consensus.raft_unreachable_peer_send_bound]
  - `ReplicaSendBounds::from_transport_timeout` gives a dial bound of a quarter of the timeout, the whole timeout for each peer's part, and a redial interval of one timeout;
  - the local bind runs before the bounded dial;
  - a peer is skipped only after `REPLICA_SKIP_AFTER_FAILED_DIALS` (2) failed dials in a row, tracked by a Tokio timer per skipped peer; a completed dial resets the count, and a local bind failure never counts;
  - `ReplicaTransportPort::{send,send_round}` delegate to it, and `egress.rs` implements `PeerLink` for `ClientEndpoint`.
- [x] [serial] `admit_failover` (`src/reliability/service/setup/decoder.rs`) denies a configuration whose `redial_after + dial + heartbeat` reaches the minimum election timeout (`redial-not-below-election-timeout`). r[molten.consensus.raft_unreachable_peer_send_bound]

## Phase 2: Tests

- [x] [parallel] Paused-time tests over a scripted `PeerLink` that records each dial's start (`src/fabric_consistency/raft/iroh/tests/reachability.rs`), reusing the now generic `LeaderPorts` (`tests/heartbeat.rs`). r[molten.consensus.raft_unreachable_peer_send_bound]
  - `send_bounds_derive_from_the_transport_timeout_and_deny_a_timeout_without_a_dial_bound`
  - `a_peer_that_never_completes_its_dial_costs_the_round_only_the_dial_bound`
  - `a_connected_peer_with_a_slow_large_exchange_keeps_the_whole_transport_timeout`
  - `one_failed_dial_never_skips_the_next_round_and_two_in_a_row_do`
  - `a_skipped_peer_is_dialled_again_once_its_redial_interval_ends_and_recovers`
  - `a_local_bind_failure_never_counts_as_a_failed_dial`
- [x] [parallel] Real-Iroh heartbeat test: an 8 s transport timeout, so the stopped peer's 2 s dial bound exceeds the 1 s bound on the live follower hearing the heartbeat; the round ends within the dial bound (`tests/heartbeat.rs`). r[molten.consensus.raft_unreachable_peer_send_bound]
- [x] [parallel] Admission test `admission_denies_a_redial_dial_and_heartbeat_that_reach_the_election_timeout`: the recipe is admitted with a 7-tick heartbeat and denied with an 8-tick one (`src/reliability/service/harness/scenarios/failover.rs`). r[molten.consensus.raft_unreachable_peer_send_bound]
- [x] [parallel] Show the dial-bound test fails when the dial bound equals the transport timeout (the unfixed timing), then passes once the bound is restored. r[molten.consensus.raft_unreachable_peer_send_bound]

## Phase 3: Docs

- [x] [parallel] Describe the send-round bounds, the two-failure skip, the bind split and the admission rule in `docs/distributed-system-fabric.md`, `docs/fabric-port-ownership.md` and `docs/chaoscontrol-guest-node.md`, and in the comments on `ReplicaTransportEffects` and `ExplicitNodeTransport::new`. r[molten.consensus.raft_unreachable_peer_send_bound]

## Phase 4: Validation

- [x] [serial] Run the full `nextest` CI profile, Clippy, Octet, the Tracey check and strict Cairn validation on the integrated tree, rerun the production cohort's stopped-member fault and compare write latency with `r3-20261201-snapshot-catch-up`; then sync and archive. r[molten.consensus.raft_unreachable_peer_send_bound]

## Verification (2026-12-01, StoppedPeerRound, worktree on `9b6747e17`, after review ReviewStoppedPeer)

- `aremote 'cargo test -p molten --lib -- fabric_consistency::raft fabric_transport reliability::service fabric_consistency::tests'`: 278 passed, 1 failed, 2 ignored. Passing tests include:
  - the six `iroh_reachability_tests`;
  - the real-Iroh `iroh_tests::{egress,heartbeat,auth}` transport tests;
  - the live cluster tests;
  - the reliability harness, including `harness::failover::{two_recipe_hosts_elect_and_commit_while_the_first_voter_is_down,admission_denies_a_redial_dial_and_heartbeat_that_reach_the_election_timeout}`.
- The one failure is `harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` (`ports.rs:131`). After it drops a claim, it re-probes an ephemeral port that any concurrent port-0 bind on the host can take in between. It failed in two of the three full runs, and passes alone: `aremote 'cargo test -p molten --lib -- a_claimed_port_cannot_be_claimed_again iroh_tests::heartbeat'` gave 2 passed. This change does not touch it.
- The real-Iroh heartbeat test took about 2 s: the stopped loopback peer's dial ran to its 2 s dial bound instead of failing fast, and the live follower still heard the heartbeat within 1 s.
- Before the fix (first review round, same dial-bound path): with `REPLICA_DIAL_TIMEOUT_DIVISOR = 1`, `a_peer_that_never_completes_its_dial_costs_the_round_only_the_dial_bound` failed with "the stopped peer held the round for 1s". With 4 it passes.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: exit 0, no warnings. `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings. `cargo fmt --all --check`: clean. Strict `cairn validate` and `cairn gate proposal|design|tasks bound-stopped-peer-send-rounds`: pass.
- No multi-process latency assertion is added: the harness processes run on wall-clock time, so a per-round bound there would depend on host load (see design, Open questions).

## Verification (2026-12-01, Aspen R4 integration and cohort)

- R4 (`fa29cc29c`): `aremote 'cargo nextest run --profile ci'`: 2955 passed, 43 skipped. `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`. `anix build --keep-going` of all 138 checks built after two follow-ups: the chunk-store test move (`650bef04a`) and the Tracey baseline for the archived R4 requirements (`fa29cc29c`). That includes `clippy` and `inherited-tracey-debt`. Strict `cairn validate` passes.
- Production cohort `onix-home-lan-3vm-v1`, stopped-member fault. `r5-20261201-snapshot-catch-up` ran R5 (`b79168877`), which contains this change unchanged. Its fault phase held molten-vm-bd1 stopped for 620 s, against 4,220 s in `r3-20261201-snapshot-catch-up`.

  | Fault phase (bd1 stopped) | R3 | R5 |
  |---|---|---|
  | Successful writes, p50 | 4,551 ms | 743 ms |
  | Successful writes, p90 | 7,860 ms | 1,289 ms |
  | Successful reads, p50 | 2.2 s | 339 ms |

  The R5 figures cover 1,724 writes. In the R5 control phase, with all three members up, writes took p50 461 ms. A stopped member now costs writes about 1.6× instead of about 7.5×.
