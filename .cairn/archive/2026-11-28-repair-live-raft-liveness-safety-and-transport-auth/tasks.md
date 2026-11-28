# Tasks

- [x] [serial] Update `TokioReplicaPort` (`src/fabric_consistency/raft/time/mod.rs`) to abort opposing timer handles on role change, and make stale/role-mismatched timer events benign no-ops in `election.rs` and `reliability/service/host/runtime.rs`. r[molten.consensus.raft_timer_lifecycle_safety]
- [x] [serial] Fix `ReadProbe` handling in `src/fabric_consistency/raft/transition/message/read.rs` so lagging followers confirm leadership and preserve higher-term updates without crashing. r[molten.consensus.raft_replication_and_recovery_liveness]
- [x] [serial] Fix `AppendEntries` duplicate `request_ref` validation (`replication.rs`, `validation/p000/body.rs`) to exclude uncommitted conflicting suffix entries scheduled for truncation. r[molten.consensus.raft_replication_and_recovery_liveness]
- [x] [serial] Implement bounded chunking in `advance_leader_commit` within `max_effects_per_step`, ensure followers can compact before hitting `max_log_entries`, and fix boundary term verification in `rejoin::repair::install_snapshot`. r[molten.consensus.raft_replication_and_recovery_liveness]
- [x] [serial] Authenticate actual remote `EndpointId` against peer context and `envelope.from` in `fabric_transport/cross_process/iroh` and `raft/iroh/mod.rs`, and isolate per-connection handshake timeouts in `raft/iroh/pump.rs`. r[molten.fabric_transport.raft_peer_auth_and_isolation]
- [x] [serial] Restrict local `Teardown` acceptance to `self.admission.endpoint`, harden write replay protection across failover/compaction, enforce fail-stop quarantine exit and `snapshot_if_due` in `Host::perform`/`wait`, and fix `fastpath/stable.rs` session dedup and voter checks. r[molten.consensus.reliability_replay_and_failstop] r[molten.consensus.raft_replication_and_recovery_liveness]
- [x] [serial] Add positive and negative multi-process/simulation regression tests for all 8 defects and run focused Raft/reliability tests, Clippy, Octet, and strict Cairn validation. r[molten.consensus.raft_timer_lifecycle_safety] r[molten.consensus.raft_replication_and_recovery_liveness] r[molten.consensus.reliability_replay_and_failstop] r[molten.fabric_transport.raft_peer_auth_and_isolation]

## Verification (2026-11-26, tasks 5-6: transport auth, replay fencing, fail-stop, fast-path ledger)

Audit claims confirmed in code before changing it: the listener echoed its own `expected_peer_context_ref`; `received_event` never compared the authenticated remote with `envelope.from`; every per-connection error after accept was an outer `Err` that ended `ReplicaIngressPump`; `Host::admit` accepted a `Teardown` naming any cohort endpoint; nonces were node-local only; `perform` mapped `Failed` to an uncertain answer and kept serving; the ledger deduplicated `command_ref` globally and counted every acknowledger.

Write replay design (approved by the integration owner): signed invocations (`live-client-invocation-v2`) bind `fence_term`; the executing leader denies writes whose fence differs from its Raft term before any effect, and every admitting host, the term leader included, records the nonce durably first. The in-repo adapter learns the term from an unchallenged probe (advisory, unsigned).

- `aremote 'cargo test -p molten --lib raft::iroh'`: 16 passed (new: `spoofed_sender_is_denied_before_acknowledgement_and_the_matching_voter_is_delivered`, `unadmitted_endpoint_is_refused_after_its_handshake_and_ingress_continues`, `failed_handshake_and_stalled_session_drop_only_their_connections`).
- `aremote 'cargo test -p molten --lib fabric_transport::cross_process'`: 10 passed; `federation`: 4 passed; `cluster_harness`: 8 passed.
- Review fix (admitted peers use the local listener's peer context, not the remote descriptor's): `aremote 'cargo test -p molten --lib live_cluster'`: 2 passed, 1 ignored (new: `voters_each_with_a_distinct_peer_context_elect_a_leader_and_refuse_an_unadmitted_identity`, three voters with distinct per-node contexts elect node A; an identity outside the admitted descriptors is refused). After the fix: `raft::iroh` 16 passed, `reliability` 70 passed, `federation` 4 passed, `--test directlanstreams` 44 passed / 1 ignored, clippy `-D warnings` clean.
- `aremote 'cargo test -p molten --lib reliability'`: 70 passed (new: `signed_write_replays_are_denied_across_failover_and_restart_while_a_resigned_retry_is_admitted`, `teardown_is_scoped_to_the_named_host_while_forwarded_operations_stay_admitted`, `quarantine_answers_uncertainty_and_latches_fail_stop_while_a_denial_does_not`).
- `aremote 'cargo test -p molten --lib fastpath'`: 16 passed (new: `equal_commands_from_distinct_sessions_both_apply_and_a_conflicting_retry_is_rejected`, `acknowledgements_from_outside_the_admitted_replicas_never_count`).
- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean. `cargo fmt --all` run locally.
- `aremote 'cargo test -p molten --test directlanstreams'`: 44 passed, 1 ignored (the parent-launched child role entrypoint) after aremote's remote `TMPDIR` was shortened; the unmodified `molten` baseline gives the same 44 passed, 1 ignored, so there is no regression. The earlier 10 failures were the child role's Unix socket path exceeding `SUN_LEN` under the old remote temporary directory, not a code fault.
- `aremote 'cargo test -p molten --test cliharness fabric_transport'`: 3 passed (distinct-process listener/client run over the admitted-peer listener); the `reliability` and `raft` filters match no cliharness cases.
- Not run here: Octet, the Quint replay suite (`tests/fastpathquint.rs`, driver updated), and whole-change validation (task 7).

## Verification (2026-11-26, Raft protocol tasks 1–4)

Audit claims 1–5 were confirmed in code before the fix: opposing timer handles were never aborted and stale/role-mismatched timers returned `Err` (→ `Denied`, fatal in `serve_bound`); `ReadProbe` rejected `required_index > last_log_index`; duplicate `request_ref` validation scanned the whole log before truncation; `advance_leader_commit` emitted `N + 2` effects plus two executor fences; followers appended past `max_log_entries`; recovery snapshot installation retained the suffix unconditionally.

- Timers: `TokioReplicaPort` aborts the opposing handle on each arm; `stale_timer_event` (superseded election token, election timeout at a leader, heartbeat at a non-leader) yields a state-preserving, effect-free transition, and `Host::serve_bound` skips such queued timers.
- Commit advancement commits at most `max_effects_per_step − effects − 2 fences − 2 commit records` entries per step (124 for the reliability profile); later successful responses continue it. A follower at its log bound stores and acknowledges only the prefix that fits, so commit advances and the host's `snapshot_if_due` compacts before the leader resends.
- Recovery snapshot boundary (review fixes): `rejoin::repair::install_snapshot` keeps the suffix on a matching boundary term. On a mismatch it first repairs the log: local entries at or below the snapshot boundary take the copy every complete peer report holds within its commit (at the boundary only when its term equals the snapshot's), suffix `ReplaceWithCommitted` entries take the reporting peer's committed copy (identity- and commit-checked), `KeepLocal` entries are never dropped, and only `RemoveUncommitted` entries (with nothing resolvable after them) are truncated. The repair is one `PersistEntries` mutation (truncate from the first changed index plus the repaired entries and the confirmed tail) and `FlushLog`, ahead of `PersistSnapshot`, so a crash replays either the original or the repaired term-ordered log and a committed entry never exists only on peers. Installation is deferred, keeping all local evidence, while any suffix entry is `Wait`/unresolved, a needed committed copy is not yet reported, or the repaired log would still break term order; this preserves the storage-fault recovery requirement (keep unresolved local evidence) without wedging a replica whose faulty boundary or correct suffix peers can verify.
- Recovery evidence divergence (review fixes): before any rewrite or install, `check_snapshot_evidence` compares committed evidence only — peer-reported committed copies and locally committed entries — against the snapshot: the boundary term, and within the duplicate window the request the snapshot records at each index (both directions). The same index and term with another request fails closed with `FailureClass::MalformedObservation` ("Raft recovery evidence diverges from snapshot …"): no rewrite, no install, on the first attempt and after a restart. An uncommitted local boundary entry with the snapshot's term but another request is a repairable local fault: it is not a matching boundary, so it is rewritten from the verified committed copy in the pre-snapshot `PersistEntries` (or waits while no copy is verified). Tests: `repair::tests::{a_same_term_committed_copy_with_another_request_fails_closed_before_any_rewrite, a_restart_holding_the_contradictory_boundary_fails_closed_while_committed_evidence_contradicts, a_faulty_uncommitted_same_term_boundary_is_repaired_when_committed_evidence_agrees}`; the matching-boundary helper now uses the request the snapshot records at index 1.
- Behavior change: the existing test `peer_snapshot_installation_retains_an_unresolved_suffix_after_prefix_repair` asserted suffix retention across a mismatched boundary term where both peers lack the suffix entry (decision `RemoveUncommitted`); it is now `peer_snapshot_installation_discards_a_suffix_both_peers_lack_after_a_mismatched_boundary`. `live_denies_superseded_election_timer_before_protocol_effects` and the live-service stale-timer assertion now expect a benign no-op.
- New regression tests (each fails on the old code): `time_tests::arming_heartbeats_on_election_win_cancels_the_pending_election_timer`, `time_tests::arming_an_election_timer_on_step_down_cancels_the_pending_heartbeat`, `transition_liveness_tests::{a_new_leader_ignores_the_election_timeout_it_armed_as_candidate, a_leader_that_steps_down_ignores_its_pending_heartbeat_tick, a_timeout_queued_before_an_append_entries_reset_is_ignored, a_lagging_follower_acknowledges_a_read_probe_and_adopts_its_term, a_healed_old_leader_truncates_its_suffix_and_accepts_the_committed_retry, a_full_message_batch_commits_in_effect_bounded_chunks}`, `transition_bounds_tests::a_follower_at_its_log_bound_acknowledges_what_fits_and_compacts_before_accepting_more`, `repair::tests::{a_snapshot_with_a_newer_boundary_term_discards_a_suffix_established_uncommitted, a_single_snapshot_report_defers_installation_over_an_unresolved_conflicting_suffix, a_faulty_boundary_with_a_peer_confirmed_suffix_installs_retains_it_and_rejoins, a_faulty_boundary_with_a_peer_confirmed_suffix_retains_it_and_drops_only_the_uncommitted_tail, a_committed_tail_after_replaced_entries_is_rewritten_with_the_repair_and_never_dropped, a_lost_peer_before_the_repair_defers_and_keeps_the_committed_tail, a_crash_between_the_repair_and_the_snapshot_then_peer_loss_keeps_the_committed_tail, a_faulty_higher_term_boundary_is_repaired_from_the_verified_committed_copy_and_rejoins}` (the crash test replays the pre-snapshot effects into a real Redb store, restarts it, then installs with peer C lost); negative/positive controls `a_read_probe_from_a_superseded_term_is_not_acknowledged`, `a_request_ref_repeated_against_the_retained_prefix_is_still_rejected`, `repair::tests::a_snapshot_with_a_matching_boundary_term_retains_the_suffix`, `live_ignores_superseded_election_timer_without_protocol_effects` (malformed token still denies).
- `aremote 'cargo test -p molten --lib fabric_consistency'`: 190 passed, 0 failed, 1 ignored (after all six review fixes; includes the twelve `repair::tests` and the fencing test).
- `aremote 'cargo test -p molten --lib transition_liveness_tests'`: 8 passed.
- `aremote 'cargo test -p molten --lib reliability'`: 67 passed, 0 failed.
- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean.
- `cargo fmt --all` (local); `cairn validate --root . --policy …/cairn-policy.json --strict`: valid.

## Verification (2026-11-26, defect-7 multi-process harness — IN PROGRESS, not yet green)

Harness level: **distinct OS processes**. `src/reliability/service/harness/` starts three real reliability hosts, each a separate process of the lib test binary (child entry `harness::process::host_child_entry`), through the production `Configuration::assemble` → `launch::start` → `Host::serve` path over loopback Iroh, Redb and TCP, from capability-rooted node roots (`ProcessWorkspace`). Operator material is real: recipe `materialize`, operator-signed policy/grants via `authority::provision`, node daemon init/run/status, coordination bootstrap, signed client invocations. Ports come from the OS; every wait has a deadline. Only test-only input: the node daemon's explicit fixture source, installed per host thread by `readiness::current::fixture_source` (`cfg(test)` only; full Nix-store source admission cannot run in a test binary). `cfg(test)` helpers added: `node_daemon::fixture_source_gate_for_tests`, `recipe::rebind_durable_log_records` (re-derives every identity the recipe binds to a node's durable capacity).

Tests: `locality::a_teardown_replayed_to_another_host_is_denied_while_its_named_host_stops_and_forwarding_continues` (a), `replay::signed_write_replays_are_denied_after_failover_and_restart_while_resigned_retries_commit` (b), `failstop::a_quarantined_leader_answers_uncertainty_and_fail_stops_while_plain_denials_keep_it_serving` (c), `durability::recipe_configured_hosts_commit_through_every_host_and_recover_their_logs_without_quarantine`, `durability::a_recipe_store_admits_the_buffered_raft_append_and_makes_it_durable_only_at_the_flush`, `durability::a_store_missing_either_level_denies_the_append_or_the_flush_the_raft_port_needs`, `failover::two_recipe_hosts_elect_and_commit_while_the_first_voter_is_down`, `failstop::rebinding_a_node_capacity_rederives_every_identity_the_recipe_binds_to_it`, `fabric_transport::cross_process::tests::an_exchange_to_a_stopped_peer_returns_within_its_timeout_and_the_next_one_shot_rebinds_its_address`.

Defects the harness found and fixed:
- Recipe durable mechanism declared only `machine-loss`, but the live Raft port appends at `buffered` and flushes at `machine-loss`: every recipe-configured host quarantined on its first log append (observed: `durable adapter append denied: [UnsupportedDurability(Buffered)]`). `service/profiles/mechanism.rs` now declares `["buffered", "machine-loss"]` for the durable profile and namespace atomicity domain. Durability does not weaken: Raft plans `PersistEntries` then `FlushLog` before any acknowledging send or commit (`molten-raft-core` replication/client transitions; executor stops at a failed flush, `uncertainty.rs`), and the new durability tests show a buffered append is not durable across reopen until the flush, and a store missing `machine-loss` denies the flush. Changed refs (all derived at materialization; nothing pinned in `config/`, `docs/`, `evidence/`, fixtures or the `live-reliability-profiles` check, which exports workload/fault profiles only): durable mechanism definition `profile_ref`, namespace `profile_ref`, each node's `durable_log_ref`/`snapshot_store_ref` (store identity includes the namespace), replica `profile_ref`, and grant/bootstrap refs (grants carry the configuration). `tests/collaborationnative`'s local `buffered` patch is removed (it produced the identical definition).
- Egress isolation (defect 6 family): `exchange_frame` to a stopped peer held the caller ~3.3 s after a 300 ms connect timeout (`Endpoint::close` drain), livelocking elections of the survivors (terms 1→22 in 15 s). Fixed in `cross_process/iroh/parts/shell/p002/body.rs` (2 lines: deadline + call) and new shard `p004/body.rs` (`release_client_endpoint`): a failed exchange drops the endpoint (Iroh aborts it at once, freeing a fixed client bind address); a completed exchange closes in its own task, waited on only until the exchange deadline (cancelling a started close would skip Iroh's abort and leak). Failure classes unchanged.

Commands run (leviathan, load average 32–42):
- `aremote 'cargo nextest run -p molten --lib --profile ci -E "test(/live_reliability::service::harness::/) | test(/an_exchange_to_a_stopped_peer/)"'`: 8 passed, 2 failed (failstop: the quarantining write answered `read-uncertain` instead of the quarantine diagnostic; teardown: survivors did not commit within 60 s after B stopped). In an earlier run at the same settings failstop passed; replay passed in this run.
- `aremote 'cargo test -p molten --lib reliability'`: 67 passed, 3 failed (the same harness tests, run in one process).
- `aremote 'cargo test -p molten --lib fabric_transport::cross_process'`: 11 passed.
- clippy: one finding (`items after a test module`, current.rs) fixed after the run; not re-run.
- Not done: mutation checks (revert-and-run), Octet, strict Cairn validation, green harness under load. The pre-fix recipe run is the only observed failing baseline (all harness tests failed by quarantine).

### Update (2026-11-26, defect-7 harness, second pass — still not green)

- Recipe transport timeout is now derived as min(5000 ms, election_min_ticks × tick_ms / 2) (`recipe/network.rs`), and `Configuration::load` plus recipe validation deny `transport.timeout_ms >= election_min_ticks × tick_ms` with diagnostic `transport-timeout-not-below-election-timeout` (`setup/decoder.rs::admit_failover`). Tests: `harness::failover::the_recipe_derives_a_peer_timeout_below_the_election_timeout_and_admission_denies_one_that_is_not` (positive + negative). The harness no longer overrides the timeout; harness tick is 100 ms.
- Egress fix refined: a failed exchange drops the endpoint, then waits (within the exchange deadline) until the fixed client bind address is free again.
- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean (before the last p004 change).
- Five back-to-back runs of the harness filter (load 11–30), 66–83 s wall each: NOT green. Passing every run: failstop, durability host test, durability units, rebind, timeout admission, child entry. Failing every run: teardown (survivors never elect after a host stops), replay (no commit after failover). Failing in runs 4–5: `two_recipe_hosts_elect_and_commit_while_the_first_voter_is_down` and the transport regression (`Failed to bind sockets` when the same fixed client address dials the next peer). Diagnosis: after a dial to a stopped voter, the next dial from the same fixed `client_bind_addr` in the same Raft step still cannot bind, so survivors' votes never reach each other (terms rise slowly, no leader); a voter that sorts after the live peer does not trigger it. The std-socket probe in `release_client_endpoint` does not prove Iroh can rebind.
- Mutation checks (guard reverted in the remote copy, then restored): (a) Teardown scope → teardown test fails (replay to node A answered `Ok`): detected. (b) durable nonce → replay test fails at the same-term replay (`Ok`): detected. (b) term fence → replay test failed, but at the failover step that fails without the mutation: inconclusive. (c) fail-stop latch → failstop test failed at the quarantine-diagnostic assertion, a point that has also flaked unmutated: inconclusive.
- Octet (`cargo octet check`): 1053 findings repo-wide; touched files with findings: `shell/p002/body.rs:35` (the added deadline line) and `shell/p004/body.rs:27`. Not fixed.

### Update (2026-11-26, third pass: persistent client endpoint, concurrent send rounds; harness green at low load only)

- Defect 7a, egress endpoint lifecycle (supersedes the `release_client_endpoint` workaround above): `ClientEndpoint` (`cross_process/iroh/parts/shell/p004/body.rs`) binds one Iroh endpoint per node to `client_bind_addr`, owned by `ReplicaTransportPort` (`raft/iroh/{mod,egress}.rs`). Each exchange opens and closes only its own connection. A closed endpoint is rebuilt with a bounded bind retry (at most 16 attempts within the timeout); failure is `FailureClass::TransportFailure`. The client endpoint admits no ALPN. One-shot `exchange_frame` binds a temporary `ClientEndpoint` and releases it within its timeout. `ReplicaTransportPort::new` denies peers with different client addresses or capabilities. Peer authentication is unchanged.
- Defect 7b, sequential-send churn: `ReplicaTransportEffects::send` is replaced by `send_round`. The executor (`executor/batch.rs`) runs each maximal run of consecutive `Send` effects as one round, and every other effect is an ordering barrier as before. `ReplicaTransportPort` runs each peer's envelopes in order in their own task, all peers concurrently, under one transport timeout per peer chain. A round therefore ends within one timeout.
- Defect 7c, missing leader no-op: NOT FIXED. Harness evidence: after failover, A led term 5 with log `last=2` (an entry from term 1) and `commit=1`. `is_commit_index_current` stayed false, and every linearizable read was `Retryable` for 60 s, which failed `teardown` at "forwarded read after teardown". The fix (a current-term no-op in `become_leader`, skipped by apply, dedupe and receipts, plus TLA `HandleVoteResponse`) was started and reverted unfinished; raft-core is unchanged.
- Tests added: `cross_process::tests::{a_persistent_client_endpoint_dials_a_live_peer_right_after_a_stopped_one, a_closed_client_endpoint_is_rebuilt_on_its_fixed_address, a_client_endpoint_retries_its_bind_until_the_address_is_released, a_client_endpoint_whose_address_stays_taken_fails_classified_within_its_timeout, a_client_endpoint_denies_an_input_bound_to_another_address_or_capability, an_exchange_to_a_stopped_peer_returns_within_its_timeout_and_the_next_one_shot_rebinds_its_address}`, `iroh_tests::egress::{a_send_to_a_stopped_voter_leaves_the_fixed_client_endpoint_to_the_next_voter, a_transport_whose_peers_dial_from_different_client_addresses_is_denied}`, `iroh_tests::heartbeat::a_stalled_voter_does_not_delay_the_heartbeat_to_a_live_follower`.
- Mutation (per-exchange endpoint, no bind retry): both stopped-then-live regression tests fail (live peer accept timed out). The heartbeat test was not mutation-run against a sequential `send_round`.
- Harness, five back-to-back runs (endpoint fix, before send rounds): load 13–25, 10/10 each run, 32–49 s wall. A rerun at load 36–78 gave 9, 9, 8, 10 and 10 of 10 (93–179 s): teardown failed 3 times and replay once, all from defect 7c. Not rerun after send rounds.
- Mutation checks completed: reverting the term fence (`runtime/operation.rs`) fails `replay` at `replay.rs:34` (failover replay answered `Ok`). Making `FailStop::latch` non-sticky fails `failstop` at `failstop.rs:46` (a quarantined host answers no probe). Both are restored.
- `aremote 'cargo test -p molten --lib -- fabric_consistency fabric_transport::cross_process'`: 169 passed, 1 ignored (after send rounds). Before the send-round change: `fabric_transport::cross_process raft::iroh live_cluster` 36 passed, 1 ignored. `cargo clippy -p molten --all-targets -D warnings` was clean before the send-round change and not rerun. Octet before send rounds: zero findings in `shell/p002`, `shell/p004`, `raft/iroh/mod.rs`; the harness files keep 17 findings from the previous pass. Strict Cairn: valid.

## Verification (2026-11-26, final validation)

Coverage was checked against the code. Each named test asserts both the admitted behavior and the old failure's absence. Each defect states its coverage levels:
- **Distinct-process:** separate OS processes.
- **In-process live multi-node:** several live replicas over real loopback Iroh and Redb inside one test process.
- **Deterministic multi-replica simulation:** replica states exchanging protocol messages without I/O.
- **Executor:** the real effect executor over recording ports.
- **Unit.**

The only distinct-process Raft test is `live_process::three_elects_commits_reads_and_catches_up`. It runs three OS processes that elect, commit, serve a linearizable read, then crash and recover. It is a positive baseline through the repaired election, read and replication paths, but it does not drive any defect's triggering interleaving. The only distinct-process transport test is `cliharness fabric_transport` (3 cases): a generic listener and client over the admitted-peer listener, not Raft envelopes. The NixOS VM multinode check (`checks.nixos-vm-multinode`) checks fail-closed unsigned startup and network reachability only; it starts no Raft replica or reliability host.

1. **Timer races.**
   - In-process live multi-node (new): `live_cluster::regressions::replicas_ignore_timers_queued_before_a_role_change_and_keep_serving`. The new leader handles the startup and candidate election timeouts queued before its win. A follower, and later a leader that stepped down, each handle a heartbeat tick. Every one is a state-preserving no-op, and the old leader and then its successor keep committing.
   - Deterministic simulation: `transition_liveness_tests::{a_new_leader_ignores_the_election_timeout_it_armed_as_candidate, a_leader_that_steps_down_ignores_its_pending_heartbeat_tick, a_timeout_queued_before_an_append_entries_reset_is_ignored}`.
   - Unit (real Tokio timer port): `time_tests::{arming_heartbeats_on_election_win_cancels_the_pending_election_timer, arming_an_election_timer_on_step_down_cancels_the_pending_heartbeat}`.
2. **ReadProbe at a lagging follower.**
   - In-process live multi-node (new): `live_cluster::regressions::a_lagging_follower_acknowledges_a_read_probe_that_completes_a_quorum_read`. C misses the committed append, acknowledges the probe without catching up, and its acknowledgement completes A's linearizable read.
   - Deterministic simulation: `a_lagging_follower_acknowledges_a_read_probe_and_adopts_its_term`; negative `a_read_probe_from_a_superseded_term_is_not_acknowledged`.
3. **Retried `request_ref` after a partition.**
   - In-process live multi-node (new): `live_cluster::regressions::a_healed_old_leader_durably_truncates_its_uncommitted_suffix_for_the_committed_retry`. A's uncommitted `(1, 1, R0)` and `(2, 1, R1)` are durably truncated for B's committed `(1, 2, R1)`, and after the heal A applies only R1.
   - Deterministic simulation: `a_healed_old_leader_truncates_its_suffix_and_accepts_the_committed_retry`; negative `a_request_ref_repeated_against_the_retained_prefix_is_still_rejected`.
4. **Commit chunking and the follower log bound.**
   - Deterministic simulation plus executor: `a_full_message_batch_commits_in_effect_bounded_chunks`. Leader and follower states exchange a full `AppendEntries` batch, and the real executor then applies the response under the 128-effect reliability profile.
   - Deterministic simulation: `transition_bounds_tests::a_follower_at_its_log_bound_acknowledges_what_fits_and_compacts_before_accepting_more`.
   - Why not live: the defect needs more than `max_effects_per_step − 4` entries committable in one step (12 under the live test profile, 124 under the reliability profile). The live harness caps a transport frame at 4 KiB and a durable record at 1 KiB.
   - A live attempt was removed: a 13-entry frame timed out at the listener, and a 12-entry follower append failed with `ByteLimitExceeded { actual: 3694, maximum: 1024 }`.
5. **Recovery snapshot boundary term.**
   - Deterministic multi-replica simulation: `rejoin::tests::fencing::peer_snapshot_installation_discards_a_suffix_both_peers_lack_after_a_mismatched_boundary` and the twelve `repair::tests`, where a recovering replica exchanges recovery query and report messages with peer replica states.
   - Why not live: `live_cluster::setup::recover_node_at_root` has no seam for injecting a storage fault or a snapshot.
6. **Transport authentication and isolation.**
   - In-process live multi-endpoint over real loopback Iroh: `raft::iroh::tests::auth::{spoofed_sender_is_denied_before_acknowledgement_and_the_matching_voter_is_delivered, unadmitted_endpoint_is_refused_after_its_handshake_and_ingress_continues, failed_handshake_and_stalled_session_drop_only_their_connections}` use a real listener and `ReplicaIngressPump`, with transports dialing as distinct voter keys.
   - In-process live multi-node: `live_cluster::contexts::voters_each_with_a_distinct_peer_context_elect_a_leader_and_refuse_an_unadmitted_identity`.
   - Distinct-process: only the positive baselines above.
7. **Teardown and write replay, fail-stop. Gap: unit level only.**
   - Tests: `reliability::service::tests::{teardown_is_scoped_to_the_named_host_while_forwarded_operations_stay_admitted, quarantine_answers_uncertainty_and_latches_fail_stop_while_a_denial_does_not}`, and `reliability::authority::tests::signed_write_replays_are_denied_across_failover_and_restart_while_a_resigned_retry_is_admitted`.
   - The last test runs the admission functions against two node-state roots, but no replica or host runs.
   - No simulation or live multi-node harness reaches `reliability::service::Host`. `service::start` needs an operator-issued authorization grant, a native readiness record and a validated node source gate, and no VM check starts a reliability host.
   - The tests drive the exact functions `Host::admit`, `perform`, `wait` and `serve_bound` call: `admit_scope`, `operation_response`, `FailStop::settle`, `verify_request`, `consume_nonce` and `require_write_fence`.
8. **Fast-path ledger.**
   - Unit: `fastpath` `equal_commands_from_distinct_sessions_both_apply_and_a_conflicting_retry_is_rejected` and `acknowledgements_from_outside_the_admitted_replicas_never_count`.
   - Multi-replica simulation: pending. FastpathCore is adding `molten-fastpath-core` `tests::cluster::simulated_replicas_converge_on_session_keyed_ledgers_and_ignore_non_member_acknowledgements` in its own worktree. It is not merged here and was not run in this validation.
   - The Quint trace replay (`tests/fastpathquint.rs`) uses one session and only admitted replicas, so it reaches neither defect.

**Fails on the old code (mutation check).** The pre-fix code was reinstated temporarily and the tests rerun:
- Round 1 (stale election timeout returns `Err`, the `required_index > last_log_index` probe rejection, duplicate-request validation over the whole log): all three new live tests failed with `live cluster turn denied: …` at the expected turn.
- Round 2 (heartbeat at a non-leader returns `Err`): the timer test failed at the follower's heartbeat tick.
- With the source restored, all three pass.

Commands (leviathan via `aremote`, formatting locally):
- `cargo test -p molten --lib live_cluster`: 5 passed, 0 failed, 1 ignored (opt-in trace diagnostic).
- `cargo test -p molten --lib -- fabric_consistency reliability raft::iroh fastpath live_cluster federation fabric_transport::cross_process`: 274 passed, 0 failed, 1 ignored.
- `cargo test -p molten --test directlanstreams`: 44 passed, 1 ignored. `cargo test -p molten --test fastpathquint`: 4 passed.
- `cargo test -p molten --test cliharness`: 52 passed, 1 failed, 13 ignored. The failure, `cli_octet_baseline_allows_identical_noncritical_warning_and_denies_new_warning`, is a stale Octet config/profile hash in its fixture against the current workspace Octet scope, outside this change.
- `cargo clippy -p molten -p molten-core -p molten-node-host --all-targets -- -D warnings`: exit 0.
- `cargo octet check --artifact-dir target/octet`: warning-only, 1053 findings workspace-wide, 0 errors.
  - The new `live_cluster/regressions.rs` has 0 findings. Three `path_segment_repetition` findings were removed by renaming its tests so they no longer repeat the `live` module segment.
  - Other files this change touched carry 32 findings across 13 files: `transition/rejoin/repair.rs` (11), `transition/{election.rs,liveness.rs,message/replication.rs,parts/validation/p000}`, `iroh/parts/shell/{p001,p002}`, `reliability/{public/protocol.rs,service/host/runtime.rs}`, `cli/ops/reliability/authenticated.rs`, and tests. They are mostly `excessive_file_length` and `path_segment_repetition`, and are left for OctetSweep.
- Strict `cairn validate`: valid.
- **Final task left unchecked** for three reasons:
  - Defect 7 has no simulation or live multi-node coverage (above).
  - Defect 8's multi-replica simulation is pending FastpathCore.
  - The Octet source gate is not clean for this change's files.

## Verification (2026-11-26, fourth pass: leader no-op, concurrent send rounds, applied-index contract)

Merge with `cairn/swarm-core-no-std-20261126` resolved: the `ClientEndpoint` shard is `cross_process/iroh/parts/shell/p006/body.rs` and the six transport tests are `cross_process/parts/tests/p004/body.rs` (integration keeps `p004`/`p003`). The harness is split into `harness/{support,scenarios}` for Octet; test paths are `harness::{locality,failover,replay,failstop,durability}::…` and the child entry `harness::process::host_child_entry`. `tests/fixtures/fabric-boundary/` is untouched.

Additional defects the harness exposed, each fixed:

9. **Sequential sends per step (defect 7b).**
   - Harness evidence: found while diagnosing the stopped-voter failures of `locality`, `replay` and the one-voter-down `failover` test (third pass; survivors' terms crept up without a leader). The executor ran a step's `Send` effects one after another, so each heartbeat or vote to a live voter queued behind the send to the stopped voter for up to one transport timeout (at most `election_min / 2`), stretching the leader's heartbeat cadence toward the followers' election timeout.
   - Fix: `ReplicaTransportEffects::send_round`. The executor runs each run of consecutive `Send` effects as one round, and `ReplicaTransportPort` delivers each peer's envelopes in order in its own task, all peers concurrently, one transport timeout per peer chain.
   - Tests: `raft::iroh_tests::heartbeat::a_stalled_voter_does_not_delay_the_leader_tick_to_a_live_follower`, `iroh_tests::egress::{a_send_to_a_stopped_voter_leaves_the_fixed_client_endpoint_to_the_next_voter, a_transport_whose_peers_dial_from_different_client_addresses_is_denied}`.
   - Mutation: `egress::send_round` made sequential (each peer chain awaited in turn) fails the heartbeat test at `heartbeat.rs:149` (the live follower waited behind the stalled voter). Restored.
10. **Missing leader no-op (defect 7c).**
   - Harness evidence: after failover, A led term 5 with log `last=2` (a term-1 entry) and `commit=1`; `is_commit_index_current` stayed false and every linearizable read was `Retryable` for 60 s, failing `locality` at "forwarded read after teardown". At load 36–78 it caused 4 of 50 harness failures (`locality` 3, `replay` 1).
   - Fix: `become_leader` appends and flushes a current-term no-op (`append_leader_noop`, reserved refs in `molten-raft-core/src/model/barrier.rs`) unless the log is at its bound. Request dedupe, the request window, proposal outcomes and state validation skip it; a client proposal naming any reserved ref is `Denied`; an entry using only some reserved refs is rejected. TLA `HandleVoteResponse` appends it (`production-raft-model`; counts in `docs/raft-tla.md`).
   - Tests: `molten-raft-core` `tests::barrier::{an_election_win_durably_appends_a_current_term_noop_before_replicating_it, a_committed_noop_is_never_recorded_answered_or_applied_as_a_command, a_client_proposal_cannot_forge_a_noop_with_any_reserved_ref, a_replicated_entry_using_only_some_reserved_refs_is_rejected, a_leader_at_its_log_bound_appends_no_noop}` and the failover-read simulation `tests::barrier::handover::{after_failover_a_read_only_workload_is_served_once_the_leader_noop_commits, after_failover_reads_stay_retryable_until_the_leader_noop_commits}`. Shell fixtures (live_cluster, live_process, control-plane qualification, durability uncertainty, executor loss, canonical, trace capture) follow the shifted indices.
   - Mutation: with the `append_leader_noop` call removed, the failover-read simulation fails at `handover.rs:79` (the first read after failover is answered `Some((Retryable, 0))` instead of waiting for its quorum), and four other barrier tests fail. Restored. The simulation's setup no longer pins the first write's index, so the mutation fails at the read, not the fixture.
11. **Applied-index contract (defect 7d).**
   - Evidence: the collaboration three-process harness (`fabric_consistency::raft::collaboration_process::three_participant_conflict_partition_restart_snapshot_and_currentness_recovery`). Collaboration admission requires a read's index to equal `currentness.committed_index` (`currentness_extends`), and the native runtime starts its port at that index. A port that skipped no-op-only batches left the application index behind the Raft applied index after every election, so staging after a failover failed; with that port the three-process test fails (a participant exits with an error and the parent's barrier times out).
   - Fix: `CommittedBatchHandler::apply_batch` takes a `CommittedBatch` (last log index plus `CommittedCommand`s, each with its log index). Every committed batch reaches the handler, a no-op-only batch with no commands; no handler sees a no-op as a command. All seven handlers moved (collaboration `Application`, reliability `Registry`, control-plane `AppliedCommands`, live_cluster, iroh bundle, live_service and port test handlers). `Application` sets `committed_index` to each command's log index and then to the batch's last index; a command at or below it is a replay that keeps its stored result. The port receipt of a batch without a no-op keeps its exact bytes.
   - Tests: `collaboration_scope::indextests::applied_index_tracks_the_raft_applied_index_across_a_failover_leader_noop` (positive) and `a_handler_that_drops_noop_batches_is_denied_by_the_currentness_check` (negative, `collaboration-scope/stale`); `raft::port_tests::{application_hands_every_batch_its_last_index_and_never_a_noop_as_a_command, application_receipt_of_a_batch_without_a_noop_keeps_its_exact_bytes}`; the registry test applies a no-op-only batch; the three-process test, whose first read now waits for the leader's no-op and whose fixture membership expiry moved past the shifted positions.
   - Mutation: a port that skips no-op-only batches fails the positive index test (`indextests.rs:117`, application index 0 against Raft index 1), the port batch test (`ports/tests.rs:60`) and the three-process test. Restored.

Harness ×5 back-to-back on leviathan under forced load (a looping `cargo build --release -p molten` in a separate target dir, plus CPU burners whenever the 1-minute load fell below 42; load sampled every 5 s), `cargo test -p molten --lib reliability::service::harness`:

| Run | Passed | Wall | Load min / avg / max |
|---|---|---|---|
| 1 | 10/10 | 62 s | 48.9 / 52.5 / 54.2 |
| 2 | 10/10 | 56 s | 46.9 / 53.8 / 69.0 |
| 3 | 10/10 | 34 s | 69.0 / 74.1 / 78.1 |
| 4 | 10/10 | 56 s | 51.6 / 59.0 / 68.7 |
| 5 | 10/10 | 33 s | 45.6 / 49.4 / 51.6 |

50/50 passed.

Commands (leviathan via `aremote`/`anix`, formatting locally):
- `cargo check --workspace --all-targets`: clean.
- `cargo test -p molten-raft-core`: 59 passed.
- `cargo test -p molten --lib -- fabric_consistency raft live_cluster reliability fastpath fabric_transport::cross_process collaboration`: 280 passed, 0 failed, 1 ignored (includes the collaboration three-process test and the harness).
- `cargo test -p molten --features test-fixtures --test fastpathquint`: 5 passed. `--test fabricboundarycompat`: 5 passed. `--test collaborationnative`: 12 passed, 4 ignored (they need independently provisioned `MOLTEN_TEST_SOURCE_TRUST` signed producer output).
- `cargo clippy --workspace --all-targets -- -D warnings`: clean.
- `cargo octet check`: status clean, 0 findings workspace-wide (one `module_file_count` finding from the new index tests in `collaborationscope/application/` was removed by moving them to `simulation/indextests.rs`).
- `anix build -L .#checks.x86_64-linux.{molten-raft-core-no-std,production-raft-model,consensus-fastpath-quint}`: all three exit 0 (the no-std check's raft-core suite: 59 passed).
- Strict `cairn validate`: valid.
- The final task stays unchecked for the parent's repository-wide validation; the defect-8 multi-replica simulation noted above is outside this pass.

## Verification (2026-11-28, final task)

All three reasons the final validation left task 9 unchecked are resolved on integration commit `720434387`:
- Defect 7 now has distinct-process coverage (fourth pass above).
- Defect 8's multi-replica simulation is merged.
- Workspace Octet is clean.

Coverage per defect, with the highest level first. Test names are in the sections cited.
1. **Timer races.** In-process live multi-node, deterministic simulation and unit (final validation, item 1).
2. **ReadProbe at a lagging follower.** In-process live multi-node and deterministic simulation with a negative case (final validation, item 2).
3. **Retried `request_ref` after a partition.** In-process live multi-node and deterministic simulation with a negative case (final validation, item 3).
4. **Commit chunking and the follower log bound.** Deterministic simulation plus the real executor (final validation, item 4; why not live is stated there). The concurrent send rounds of defect 7b are covered over live loopback Iroh (fourth pass, item 9).
5. **Recovery snapshot boundary term.** Deterministic multi-replica simulation (final validation, item 5).
6. **Transport authentication and isolation.**
   - In-process live multi-endpoint and multi-node (final validation, item 6), plus the egress and heartbeat tests (third pass and fourth pass, item 9).
   - Distinct-process: `harness::failover::two_recipe_hosts_elect_and_commit_while_the_first_voter_is_down`. Two separate host processes elect and commit over loopback Iroh while the third voter is down.
7. **Teardown and write replay, fail-stop.** The final validation's unit-level gap is closed.
   - Distinct-process: `src/reliability/service/harness/`, three reliability host processes on the production `Configuration::assemble` → `launch::start` → `Host::serve` path (defect-7 sections and fourth pass).
   - `harness::locality::a_teardown_replayed_to_another_host_is_denied_while_its_named_host_stops_and_forwarding_continues`, `harness::replay::signed_write_replays_are_denied_after_failover_and_restart_while_resigned_retries_commit` and `harness::failstop::a_quarantined_leader_answers_uncertainty_and_fail_stops_while_plain_denials_keep_it_serving` each assert the admitted path and the denial.
   - The second and third passes record mutation checks for the Teardown scope, durable nonce, term fence and fail-stop latch. The fourth pass records 50/50 harness runs under forced load (1-minute load 45–78).
   - The unit tests named in the final validation, item 7, still run.
8. **Fast-path ledger.** Deterministic multi-replica simulation:
   - `molten-fastpath-core` `tests::cluster::simulated_replicas_converge_on_session_keyed_ledgers_and_ignore_non_member_acknowledgements`.
   - The unit tests named in the final validation, item 8.

Commands on `720434387` (leviathan via `aremote`/`anix`):
- `cargo test -p molten-fastpath-core`: 26 passed, including the cluster simulation.
- `cargo test -p molten-raft-core`: 59 passed.
- `cargo test -p molten --lib -- fabric_consistency raft live_cluster reliability fastpath fabric_transport::cross_process collaboration`: 280 passed, 0 failed, 1 ignored. This includes the reliability harness and the collaboration three-process test.
- `cargo nextest run --workspace --profile ci`: 3,918 of 3,922 passed. Four tests hit the 180 s timeout under load, and each passed when run alone (the slowest took 69 s).
- Workspace `cargo octet check`: clean, 0 findings.
- These `anix build` checks passed: `octet-workspace`, `nextest-config`, `ci-coverage-audit`, `inherited-tracey-debt`, `node-state-authority`, `license-boundary` and `feature-matrix`.
- Strict `cairn validate`: valid.
- `cargo clippy -p molten -p molten-raft-core -p molten-fastpath-core --all-targets -- -D warnings`: clean, exit 0 (rerun at closeout on the same source).
- After the sync, `tools/tracey/inherited_debt_guard.rs` reports 3,177 requirements, 1,204 referenced and 718 covered. The four requirements of this change carry compiled `impl` and `verify` markers, so the 2,459-entry debt baseline is unchanged.
