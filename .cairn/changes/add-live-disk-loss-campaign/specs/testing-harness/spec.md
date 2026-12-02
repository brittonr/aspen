# Testing harness deltas

## ADDED Requirements

### Requirement: A cohort campaign can lose one member's Raft state and observe its rebuild
r[molten.testing.live_cohort_disk_loss] For a `disk-loss` fault the cohort campaign driver MUST stop the target's coordination unit, and only once its process is gone and the unit inactive MUST delete exactly the target's Raft namespace (`<state root>/ledger/coordination/fabric-durability.redb` and `<state root>/ledger/coordination/snapshots`) and nothing else, then start the unit after `down_ms`. Before it stops anything the driver MUST prove that the ssh destination holds the member's peer address and that the remote unit serves the selected state root, and MUST otherwise refuse, stopping and deleting nothing. Its effect record MUST state the before and after PIDs, the paths targeted, the paths removed, and the rebuild the restarted member reported. The driver MUST state `fault-not-applied` when the wipe left any of the namespace, the store did not exist, or the member never reported a rebuild, and `fault-not-recovered` when the member did not report its rebuild finished within the recovery deadline.

#### Scenario: A dry-run disk loss wipes one namespace and observes the rebuild
- GIVEN an admitted disk-loss selection over the dry-run guest cohort
- WHEN the driver runs it
- THEN it sends one wipe of exactly the target's two namespace paths for its stopped process, the record states both removed and the rebuild entered and finished, and the run is bounded-live-valid in shape.

#### Scenario: An unobserved wipe or rebuild is not applied
- GIVEN a wipe that fails, a member that never reports a rebuild, or one that never reports it finished
- WHEN the driver runs the disk loss
- THEN it states `fault-not-applied` or `fault-not-recovered`, and the run does not import.

### Requirement: Disk-loss evidence imports only with its wipe and rebuild observed
r[molten.testing.live_disk_loss_evidence] Intake MUST bind a `disk_loss` effect record to a `disk-loss` policy and MUST refuse it unless every node shows its process vanished and restarted under a new PID, a wipe of exactly the Raft namespace under one state root whose store was removed and none of which remained, a rebuild reported entered and finished, nonzero distinct PIDs, and a namespace under the member's admitted state root. Standalone import MUST load the digest-bound effect record of a disk loss and run the same record checks, never accepting its label alone. Intake MUST refuse a wipe in any other fault's record. Import MUST admit the `disk-loss` mechanism with the generic disruption and recovery bounds.

#### Scenario: A valid disk-loss run imports as disk-loss evidence
- GIVEN a retained disk-loss campaign with its wipe and rebuild observed
- WHEN intake and import run
- THEN the observed fault's mechanism is `disk-loss` and the receipt is bounded-valid.

#### Scenario: A run whose wipe or rebuild was not observed is refused
- GIVEN the record without a wipe, with the store kept, a path left, a path outside the namespace, or a rebuild not entered or not finished
- WHEN intake converts it
- THEN it refuses with `EffectRecord`.
