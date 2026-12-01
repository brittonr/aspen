# Consensus deltas

## ADDED Requirements

### Requirement: Only the snapshot catch-up restart may declare a whole-fault-phase heal deadline
r[molten.consensus.live_catch_up_heal_deadline] The live fault profile MUST identify the snapshot catch-up run on its process-restart mechanism (`snapshot_catch_up`), so that campaign admission, intake and evidence import all see the same identity. Fault admission MUST admit a catch-up restart's heal deadline up to `MAX_CATCH_UP_HEAL_DEADLINE_MS` (3,600,000 ms, the register profile's recovery-timeout cap). It MUST keep every other process restart's heal deadline within the generic 120,000 ms bound, and the catch-up restart's hold (`down_ms`) and recovery, stable-membership and final-read bounds within that same bound. Only a process restart MAY carry the catch-up mark. Campaign admission, the campaign driver and evidence import MUST admit a catch-up restart only over a plan with more fault-phase writes than the 2,048-entry snapshot threshold; import MUST deny any other as `Fault`. Evidence import MUST accept a catch-up disruption within its declared heal deadline and MUST deny one beyond it as `Fault`. The Nickel contracts MUST state the same cap, MUST refuse the mark or the catch-up deadline on a plain restart, and the cohort's catch-up selection MUST declare the catch-up deadline.

#### Scenario: A catch-up member down for the whole fault phase imports
- GIVEN a catch-up restart declaring a 3,600,000 ms heal deadline whose member stayed down for 620 s
- WHEN offline import runs
- THEN it imports as `bounded-valid`.

#### Scenario: The catch-up deadline is not a general restart deadline
- GIVEN a plain process restart declaring a heal deadline above 120,000 ms, or carrying the catch-up mark in Nickel
- WHEN fault admission, campaign admission, the Nickel contract or import runs
- THEN it is refused, and import denies it as `Fault`.

#### Scenario: Catch-up bounds stay bounded
- GIVEN a catch-up restart declaring a heal deadline above the cap, an observed disruption beyond its declared deadline, a hold or a recovery deadline above 120,000 ms, or a plan with no more fault-phase writes than the snapshot threshold
- WHEN fault admission, campaign admission or import runs
- THEN it is refused, and import denies it as `Fault`.
