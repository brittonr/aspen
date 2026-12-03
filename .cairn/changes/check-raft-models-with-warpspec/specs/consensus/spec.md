# Consensus deltas

## ADDED Requirements

### Requirement: The Raft models are cross-checked by warpspec under an encoding TLC proves equal
r[molten.consensus.raft_models_warpspec_cross_check] `verification/tla/AspenRaft.tla` and `verification/tla/AspenRaftDiskLoss.tla` MUST share one network encoding that the warpspec model checker can compile: canonical per-pair slots of integer message codes, one type table in `AspenRaft.tla` covering every message type of both modules, and receipts and drops that walk the receiver's inbox. A change of encoding MUST be shown to leave the state space unchanged: TLC on the model before and after it, at the same bounds, MUST report the same distinct-state count, the same verdict and, for a violation, the same invariant and trace length, and, with one worker, the same depth. Every configuration TLC finishes, base and disk loss, MUST also be checked by warpspec's CPU driver at the pinned warpspec commit, and warpspec MUST agree with TLC exactly on distinct states and, against a one-worker TLC run, on depth. Configurations TLC cannot finish within the campaign's per-run limit MAY be checked by warpspec alone; their states, depth, time and verdict MUST be recorded in `docs/raft-tla.md` and stated there as evidence only of a younger checker cross-validated on the smaller configurations. TLC MUST remain the campaign's checker: the `production-raft-model` flake check runs TLC only, each run within its 40-minute limit, and no campaign verdict depends on warpspec.

#### Scenario: The re-encoded disk-loss model has the state space of the original
- GIVEN `AspenRaftDiskLoss.tla` over the set-of-records network and over the slot encoding, with the model otherwise unchanged
- WHEN TLC checks every disk-loss configuration it finishes on both
- THEN each pair reports the same distinct-state count and verdict, the same invariant and trace length for a violation, and the same depth for one-worker runs

#### Scenario: warpspec agrees with TLC
- GIVEN a base or disk-loss configuration that TLC finishes
- WHEN warpspec's CPU driver checks it
- THEN warpspec reports TLC's distinct-state count and one-worker depth, and the same violated invariant for a mutant or witness

#### Scenario: A mutant beyond TLC's limit still fails under warpspec
- GIVEN the five-voter majority-floor mutant
- WHEN warpspec checks it
- THEN it reports an Election Safety violation

### Requirement: The disk-loss model counts only current-round reports and treats a snapshot as a log
r[molten.consensus.disk_loss_model_report_fidelity] `verification/tla/AspenRaftDiskLoss.tla` MUST give each process start of a rebuilding member, a disk loss or a restart before admission, a round ref that no recovery query or report then in flight carries; its queries MUST carry that ref, reports MUST echo the query's ref, and a floor-phase member MUST count only a report carrying its current ref, observing any other only for its term, as `diskloss::fence::observe_report` does. A report MUST state whether the reporter holds a log entry past its snapshot boundary and whether it holds a snapshot, and only a report with neither MUST count as empty. The campaign MUST include a reachability witness in which a peer holding a snapshot and no log entry answers a floor-phase member's current-round query and the member counts the report as not empty.

#### Scenario: A report from an earlier round does not count
- GIVEN a rebuilding member that restarts while its query of the previous round, or the report answering it, is in flight
- WHEN that report reaches it
- THEN the member observes the report's term and does not count the report toward its floor

#### Scenario: A snapshot-only peer is not an empty peer
- GIVEN the snapshot-only witness configuration
- WHEN TLC checks it
- THEN it reports a violation of `SnapshotOnlyReportNeverCounted` whose last state has a floor-phase member that counted the snapshot-only peer's report and is no longer empty
