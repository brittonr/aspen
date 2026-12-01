## Context

The cohort campaign requirement (`molten.testing.live_cohort_campaign`, change `admit-live-raft-production-cohort`) has the guest cohort campaign driver retain a history, the effect record and readiness observations that `molten reliability intake` and `import` admit. At R2 (`1b4234753`) three fault kinds failed to import, each for a reason in the driver or the host rather than in the cohort's safety:

- `forward` in `src/reliability/service/host/runtime.rs` answered a follower's missing or stale leader with `protocol::uncertain`, although nothing had been sent on;
- `workload::wave` sent each operation once (ordinal 0 only), and `final_reads` took one attempt per endpoint;
- `stabilize` declared `ready` on term agreement alone, which a leaderless cohort satisfies during its 2-4 s election (`ELECTION_MIN/MAX_TICKS` 20/40, `tickMs = 100`);
- `retained::admissions` read each admission once, before the fault, and the authority unit of a rebooted guest issues a fresh grant (`nix/modules/molten-coordination.nix`, `authorityScript`).

## Decisions

### Decision: Forwards that send nothing are pre-effect denials

**Choice:** `runtime::leader_route(admission, leader_id, request)` returns the leader's admitted endpoint, or the denial `forward` answers: `leader-not-observed` (no leader, or one outside the admitted peers) or `leader-not-current` (the node itself), each a `fail` with `pre_effect_denial` built by `runtime::denied`. The forward itself goes through `client::forward_at`, which answers `leader-unreachable` the same way when the connection to the observed leader never opened; a loss after that stays `info`. `protocol::is_routing_denial` names the three, and the replay checks (`campaign/probes/replaycheck.rs`, the harness's `attempt_until_judged`) treat them as judged by no leader.

**Rationale:** A follower keeps the leader it observed until its own election timer fires, at least 2 s after the leader died. At R2 every follower forward in that window hit a refused connection and answered `info`. Each of the three cases returns before any byte reaches a leader, so the request had no effect. The accepted operation-history requirement (`molten.consensus.live_operation_history`) maps definite pre-effect denials to `fail`, which the checker drops from its search and the history audit does not count as uncertain.

### Decision: An unchallenged probe reports the observed leader

**Choice:** `Response.leader_id: Option<String>` (`serde(default, skip_serializing_if = "Option::is_none")`). `probe::advised` sets `fence_term` and `leader_id` from the replica state only when the probe carries no challenge.

**Rationale:** The driver needs to know that the cohort has a leader before it declares `ready`. The fallback, a signed `Phase::Recover` per endpoint, would gate on the same fact through a heavier path. OnixOS was checked before choosing the field (OnixOS `cairn/molten-live-reliability-20261129`, `792ca2e3`): its `AdapterResponse` in `cli/src/pure_domains/live_campaign.rs` does not deny unknown fields ("Unknown product fields are tolerated"), and `tools/live-reliability/verify.py` does not parse client responses. Aspen's own `Response` keeps `deny_unknown_fields`; a response without the field still parses.

### Decision: Ready needs one agreed leader over one maximal election

**Choice:** `verify::agreement` probes every endpoint and returns the term and leader only when all report the same term and the same `Some(leader)`, and that leader is a cohort member. `verify::Streak` counts consecutive agreed rounds and restarts on any term or leader change. `stabilize` declares `ready` once the streak has `stable_membership_observations` rounds spanning `verify::stable_window_ms(fault) = max(fault.stable_membership_ms, ELECTION_WINDOW_MS)`. The post-phase `verify::cohort` uses the same agreement.

**Rationale:** A campaign selection carries no cohort tick, so `ELECTION_WINDOW_MS = 4000` is the deployed cohort's `ELECTION_MAX_TICKS × tickMs` (40 × 100 ms). A leader that holds for one maximal election has outlasted any election its followers could have started.

### Decision: Retry only what cannot have taken effect twice unobserved

**Choice:** `workload::retried` runs an operation's attempts in its own process slot. A retry follows an attempt that is a pre-effect denial (any function) or an `info` read, after one probe interval, while `ordinal < max_attempts_per_operation` and less than `recovery.timeout_ms` has passed since the first attempt. An `info` read is retried only while its endpoint names a leader that itself answers an unchallenged probe. `wave` runs `retried` per operation, and `final_reads` judges each endpoint by its last attempt. Intake's `recovery::final_read` builds the row from the operation's last invoke.

**Rationale:**

- The operator decided (2026-11-30) to retry no uncertain write until the pinned checker's handling of an uncertain write and its retry is confirmed. Read from source, ChaosControl's `semantic_history.rs` (`9933684a`) admits each attempt as its own operation, and branches every `info` attempt on took-effect or not, independently; Fail attempts leave the search. That is the treatment a retried uncertain write needs, but it is a reading of source, not a confirmation for the pinned executable, so writes stay unretried.
- A down member refuses connections, which the client records as `info`. Retrying such a read would add an uncertain outcome per attempt without any chance of an answer, so the probe gate keeps it at one.
- The register model required the attempt a retry follows to be `info`. `audit::validate_invoke` now also accepts `fail`: a denial took no effect, and an acknowledged or pending attempt still cannot be retried.

### Decision: Readiness binds both admissions, and intake bounds their difference

**Choice:** `retained::readmitted` returns the setup admissions, with each boot-cycle target read again after recovery. `readiness/<node>.json` is `molten.live-readiness-observation.v2` with `setup_admission` and `admission`; readiness verifies against `admission`. `intake::recovery` accepts only v2 (a v1 document no longer parses) and refuses with `Issue::Recovery` unless the probe key and the probe state other than `grant_ref` and `bootstrap_ref` equal the setup's, and the grant and bootstrap equal the setup's too unless the operator-selected fault is a VM reboot or VM power loss of that member. The OnixOS runner's readiness hook (`nix/live-reliability/readiness.nix`) reads the admission once, before the workload, and states it as both.

**Rationale:** `independent_lowerings_share_configuration_and_differ_only_in_validity` lowers one cohort twice, as a boot does, and pins the changed fields: `grant_ref` (the grant's validity window changes) and `bootstrap_ref` (bound to the grant). Group, membership, generation, transport session and probe key stay fixed. The grant is current, because `verify-readiness` calls `grant.verify_current` before it signs, and the signed probe binds `grant_ref`.

### Decision: An R2-shaped dry-run cohort

**Choice:** The dry-run cohort models a leader. A lost leader stays the leader every member observes for `simulated::ELECTION_MS = 3000`; until then a follower forwards to it and, while it is down, answers `leader-unreachable` as a pre-effect denial, as a host does. Then a quorum elects its first member in a new term, and a cohort without a quorum observes no leader (`leader-not-observed`). A restarted process observes no leader until one leads without a pending election. Admission (the nonce marker) precedes routing. `Cohort::with_election_ms` sets another delay. The shared test profile uses the live probe interval (250 ms) and recovery timeout (30 s).

**Rationale:** The R2 failures come from the 2-4 s window in which followers still forward to the dead leader. `r2_shaped_leader_kill_and_majority_stop_stay_within_the_deployed_uncertainty_bound` runs `config/live-reliability/profile.ncl` unmodified (32 operations, concurrency 2, three attempts, `max_uncertain = 16`) with the leader as the `process-restart` target and a two-member `majority-stop`, requires every `info` outcome to come from a stopped member, and requires both campaigns to import.

## Risks / Trade-offs

- **Longer campaigns.** Ready now waits at least 4 s of agreed leadership, and retries add up to two probe intervals per operation. Fault segments may outlast the hold; the heal deadline (120 s) still bounds them.
- **More events.** Retries and the longer stable window add events. The R2-shaped dry runs under the deployed profile validate within `max_events`; a live campaign with more retries than they exercise could exceed it, which the driver's history audit would state.
- **Schema change.** Readiness observations retained before this change (v1) no longer import. No such evidence is checked in, and the R2 runs did not import.
- **Advisory leader.** `leader_id` is unsigned. A lying endpoint could hold `ready` back or let it through early; the signed readiness probe, which needs authenticated quorum currentness, still decides the evidence.
- **Uncertain writes.** Writes that come back `info` stay unretried until the operator confirms the pinned checker's treatment; their count stays bounded by the operations a down member serves.

## Open questions

- Confirming the pinned checker executable's treatment of a retried uncertain write (Risk 1 of the R3 design) remains an operator step; this change does not enable such retries.
- `vm-power-loss` recovers automatically only where the node daemon classifies the interrupted run (change `pace-node-control-service`); otherwise its restart stays an operator step, as `docs/fabric-port-ownership.md` states.
