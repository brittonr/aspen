## Why

At Aspen R2 the guest cohort campaigns for `process-restart`, `majority-stop` and `vm-reboot` did not import, although the checker's verdict was `valid` in every run.

- **Uncertain outcomes past the bound.** The driver sent each fault-phase operation once, right after the fault. A follower keeps the leader it observed until its own election timer fires (at least 2 s), so after the leader was killed each follower still forwarded to it; the connection was refused before any byte was sent (`public/client.rs`), and the follower answered uncertain (`info`). A follower that already observed no leader answered `leader-not-observed` as `info` too. The R2 `process-restart` history carries 19 `info` outcomes in 21 fault-phase operations, past the profile's `max_uncertain = 16`, so the driver's own history audit recorded `history:bounds` and intake refused the campaign.
- **Ready without a leader.** The driver declared `ready` once three probe rounds agreed on a Raft term over 500 ms. The deployed cohort elects within 2-4 s, so the final reads, sent once each, met a leaderless cohort.
- **Stale readiness admission after a boot.** The driver read each member's readiness admission once, at setup. A guest boot issues a fresh grant, so the rebooted member's verified readiness bound a grant the retained admission did not, and import denied it (`evidence-denied:Recovery`).

The operator decided on 2026-11-30 to go to R3, to retry only pre-effect-denied writes and uncertain reads until the pinned checker's handling of a retried uncertain write is confirmed, and to keep `vm-power-loss` automatic recovery an operator step wherever an adapter's crash class is not established.

## What Changes

- **Pre-effect routing (host).** A follower that observes no leader, records itself as leader while it is not, or cannot open a connection to the leader it observes, answers `leader-not-observed` / `leader-not-current` / `leader-unreachable` as a definite pre-effect denial (`fail`).
- **Advisory leader (protocol).** `Response` gains an optional `leader_id`, set only on an unchallenged probe from the node's observed leader, like `fence_term`. It is unsigned and only gates the driver.
- **Bounded retries (driver).** A pre-effect-denied attempt, or a read that came back `info`, is retried as the next attempt of the same logical operation, one probe interval later, within the admitted attempt count and the recovery timeout, and an `info` read only while its endpoint names a leader that itself answers a probe. A write that came back `info` is never retried. Final reads retry the same way.
- **Ready on a known leader (driver).** `stabilize` and the post-phase checks count a round only when every endpoint reports one term and one cohort member as leader; `ready` also needs the agreement to hold over at least one maximal election (4000 ms).
- **Boot-cycle readiness (driver and intake).** After a `vm-reboot` or `vm-power-loss` the driver reads the target's admission again. `readiness/<node>.json` becomes `molten.live-readiness-observation.v2` with both admissions. Intake accepts only v2, verifies against the post-recovery admission, and bounds the change: only the boot-cycle target may carry a fresh grant and its bootstrap.
- **Model.** The register history audit lets a retry follow a definite pre-effect denial, as well as an uncertain outcome.

## Impact

- **Files**: `src/reliability/public/protocol.rs` (and its fixture server); `src/reliability/service/host/{probe,runtime}.rs`, `src/reliability/service/host/runtime/routetests.rs`; `src/reliability/campaign/{execution,faulting,simulation,admission}/**`; `src/reliability/import/{intake.rs,intake/{recovery,fixture}.rs,evidenceprooftests.rs}`; `crates/molten-reliability-model-core/src/history/audit.rs` and its register tests; `src/reliability/service/recipe/cohorttests.rs`; `nix/live-reliability/readiness.nix`; `docs/fabric-port-ownership.md`.
- **Testing**: host routing and probe tests; dry-run simulation tests for boot-cycle re-admission, leader-gated readiness and bounded retries; a model test for a retry after a denial; an R2-shaped leader-kill `process-restart` and a `majority-stop` under the unmodified deployed profile; the existing every-fault-kind dry-run import.
- **Behaviour**: campaign histories gain retry attempts and more `stable-membership` samples; readiness observations change schema (v1 is refused); a follower's leaderless or unreachable-leader forward answers `fail` instead of `info`.
- **Rollout**: every member and the controller move to R3 together. An R2 binary's `Response` denies unknown fields, so it rejects a response carrying `leader_id`, and an R2 controller cannot judge R3 retries.
- **Non-claims**:
  - a dry run is not evidence;
  - no uncertain write is retried, and nothing here confirms the checker's treatment of one;
  - `vm-power-loss` recovers without an operator only where the node daemon classifies the interrupted run;
  - the leader a probe reports is advisory and unsigned; evidence rests on the signed readiness probe.
