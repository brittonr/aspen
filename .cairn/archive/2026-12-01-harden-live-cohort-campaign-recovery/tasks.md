## Phase 1: Host and protocol (B2, B3)

- [x] [serial] Answer a follower's forward that sends nothing (`leader-not-observed`, `leader-not-current` from `runtime::leader_route`, which returns the denial response; `leader-unreachable` from `client::forward_at` when the connection to the observed leader never opened) as a pre-effect denial (`src/reliability/service/host/{runtime,forwarding}.rs`, `src/reliability/public/client.rs`). Add `protocol::is_routing_denial` and let the replay checks (`campaign/probes/replaycheck.rs`, `service/harness/scenarios/replay.rs`) treat routing denials as judged by no leader. r[molten.consensus.reliability_pre_effect_routing]
- [x] [serial] Add the optional, advisory `Response.leader_id` (`src/reliability/public/protocol.rs`) and set it with `fence_term` on unchallenged probes only (`probe::advised`, `src/reliability/service/host/probe.rs`). OnixOS `792ca2e3` tolerates the field: its `AdapterResponse` does not deny unknown fields and `verify.py` parses no client response, so no signed-`Recover` fallback is needed. r[molten.consensus.reliability_probe_leader]
- [x] [parallel] Add the host tests in `src/reliability/service/host/runtime/routetests.rs`: a follower without a current leader denies before any effect (asserted on `leader_route`'s response); a forward whose connection never opened is denied `leader-unreachable` while a lost one stays `info`; only an unchallenged probe carries the leader; a response without the leader still parses and one with it round-trips. Refuse a routing denial as a fenced replay (`phasetests.rs`). r[molten.consensus.reliability_pre_effect_routing] r[molten.consensus.reliability_probe_leader]

## Phase 2: Campaign driver (B1, B2, B3)

- [x] [serial] Replace `workload::term` with `workload::probe_view` (term and observed leader). Add `verify::agreement`, `verify::Streak`, `verify::stable_window_ms` and `ELECTION_WINDOW_MS = 4000`; gate `stabilize` and `verify::cohort` on one agreed cohort leader over the window. r[molten.testing.live_cohort_leader_stability]
- [x] [serial] Add `workload::retried` and `workload::is_retryable`: retry pre-effect denials and `info` reads (the latter only while the endpoint names a leader that itself answers a probe), one probe interval apart, within the attempt bound and the recovery timeout; never an `info` write. Run it per operation in `wave`; judge final reads by their last attempt. Let the register audit (`crates/molten-reliability-model-core/src/history/audit.rs`) admit a retry after `fail`. r[molten.testing.live_cohort_bounded_retries]
- [x] [serial] Re-read boot-cycle targets' admissions after recovery (`retained::readmitted`) and retain `molten.live-readiness-observation.v2` with `setup_admission` and `admission`; emit the same shape from the OnixOS runner hook (`nix/live-reliability/readiness.nix`). r[molten.testing.live_cohort_boot_cycle_readiness]
- [x] [serial] Model a leader in the dry-run cohort: a lost leader stays observed for `ELECTION_MS = 3000`, during which followers forward to it and answer `leader-unreachable` while it is down, as a host does; then a quorum elects a new leader, or none is observed (`leader-not-observed`); a restarted process observes none until a leader leads without a pending election. Align the shared test profile with the live probe interval and recovery timeout. r[molten.testing.live_cohort_leader_stability]

## Phase 3: Intake (B1, B3)

- [x] [serial] Accept only v2 readiness observations in `intake::recovery`, expect the post-recovery admission, and refuse with `Issue::Recovery` any change beyond a fresh grant and bootstrap on the member the operator-selected VM reboot or VM power loss restarts. r[molten.testing.live_cohort_boot_cycle_readiness]
- [x] [serial] Build each final-read recovery row from the operation's last attempt (`recovery::final_read`), still requiring `ok`. r[molten.testing.live_cohort_bounded_retries]

## Phase 4: Tests and docs

- [x] [parallel] Boot-cycle readiness tests (`src/reliability/campaign/simulation/readinesstests.rs`): a VM reboot whose target reissues its grant imports; a changed group, membership, generation, transport session, readiness or probe key is refused (`Recovery`); a reissued grant without a boot cycle of that member is refused; a v1 observation is refused. Pin the rotating fields in `independent_lowerings_share_configuration_and_differ_only_in_validity` (`src/reliability/service/recipe/cohorttests.rs`). r[molten.testing.live_cohort_boot_cycle_readiness]
- [x] [parallel] Leader-stability tests (`src/reliability/campaign/simulation/leadertests.rs`): an agreed term without a known leader never becomes ready; a leader or term change restarts the count; an agreed leader held for the whole window becomes ready after the election. r[molten.testing.live_cohort_leader_stability]
- [x] [parallel] Retry tests (`src/reliability/campaign/simulation/retrytests.rs`, `crates/molten-reliability-model-core/src/tests/retry.rs`): `info, info, ok` gives three linked attempts and an importing campaign; exhausted attempts and the recovery timeout leave the last outcome; uncertain writes and reads of a down member are not retried while denied writes are; the R2-shaped leader-kill `process-restart` and `majority-stop` stay within `max_uncertain = 16` under the deployed profile; a retry after a denial validates. r[molten.testing.live_cohort_bounded_retries]
- [x] [parallel] Keep `dry_run_campaigns_of_every_fault_kind_import_as_bounded_evidence` passing. r[molten.testing.live_cohort_bounded_retries] r[molten.testing.live_cohort_leader_stability] r[molten.testing.live_cohort_boot_cycle_readiness]
- [x] [parallel] Document the recovery rules and the `vm-power-loss` operator step in `docs/fabric-port-ownership.md` (guest cohort campaigns). r[molten.testing.live_cohort_bounded_retries]

## Phase 5: Validation

- [x] [serial] Run the focused tests, Clippy, Octet, the Tracey check and strict Cairn validation, then sync and archive. r[molten.testing.live_cohort_boot_cycle_readiness] r[molten.testing.live_cohort_leader_stability] r[molten.testing.live_cohort_bounded_retries] r[molten.consensus.reliability_probe_leader] r[molten.consensus.reliability_pre_effect_routing]

## Verification (2026-11-30, harden-live-cohort-campaign-recovery)

- `aremote 'cargo test -p molten-reliability-model-core'`: 23 passed, 0 failed.
- `aremote 'cargo test -p molten --lib live_reliability'` (after the review fixes): 166 of 167 passed; `harness::ports::a_claimed_port_cannot_be_claimed_again_until_its_claim_drops` (untouched; a port claim race on the shared build host) failed once and passed on its own rerun (2 passed). Includes `routetests`, `readinesstests`, `leadertests`, `retrytests`, `phasetests` and `dry_run_campaigns_of_every_fault_kind_import_as_bounded_evidence`.
- R2-shaped runs under the deployed profile: every `info` outcome comes from a stopped member. With the follower's forward to the dead leader answered as R2's `info`, the test fails on nine `info` outcomes at the members that stayed up.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: clean, 0 findings.
- `anix build -L .#checks.x86_64-linux.inherited-tracey-debt`: pass (dangling 0).
- `cairn validate --strict` and `cairn gate proposal|design|tasks harden-live-cohort-campaign-recovery`: pass.
- The final task stays open: sync and archive belong to the integration owner.

## Verification (2026-12-01, Aspen R6, parent)

- Operator decision (2026-12-01): this change no longer depends on `admit-live-raft-production-cohort` (`cairn change depend remove`), so the R6-validated chain can archive; `molten.testing.live_cohort_campaign`, which these requirements extend, stays in that active change with its operator tasks.
- On `molten` `5e99a6778` (R6 plus docs and the archive of `admit-snapshot-catch-up-heal-deadline`): `aremote 'cargo nextest run --profile ci'` 2979 passed, 43 skipped; `aremote 'cargo clippy --workspace --all-targets -- -D warnings'` clean; `aremote 'cargo octet check --artifact-dir target/octet'` `Status: clean`, 0 findings.
- On the production cohort at R6 (`249e20feb`, onix-core `3eac9215`), every campaign this change hardens came back `bounded-live-valid`: no-fault, temporary-partition, process-restart, majority-stop (twice), vm-reboot, vm-power-loss, stale-epoch-replay, membership-probes, snapshot catch-up and operator-recovery (`r6-20261201-*`).
