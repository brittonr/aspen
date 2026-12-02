# Consensus deltas

## ADDED Requirements

### Requirement: A member without durable Raft state rebuilds without voting until it has caught up
r[molten.consensus.disk_loss_rebuild] A static voter rebuilding because it has no durable Raft state it can vouch for MUST NOT grant a vote or pre-vote, start an election or send an acknowledgement until it holds a post-loss report from every other voter. Every member, rebuilding or not, MUST answer a rebuild's term-only recovery query truthfully with its term and log extent; a rebuilding member MUST NOT answer a storage-fault recovery query. When no report shows a log entry or snapshot, the member MUST become a voter at once, keeping its term when every reported term is the initial term and otherwise durably moving, with no vote, to one term above the highest reported term and its own term. Otherwise it MUST durably move to that fence term with no vote, follow only leaders of the fence term or later, and become a voter again only once its commit index covers an entry of a term at or above the fence. A restart before admission MUST resume the rebuild from its floor phase.

#### Scenario: One report missing keeps the floor phase
- GIVEN a three- or five-voter rebuilding member with reports from all but one other voter
- WHEN its election timer fires
- THEN it queries only the unreported peer and grants no vote

#### Scenario: Admission follows a fence-term commit
- GIVEN a fenced rebuilding member following a leader elected without its vote
- WHEN its commit index covers that leader's current-term entry
- THEN it is a voter again, holds every entry its lost acknowledgements helped commit, and clears its durable marker

#### Scenario: A cohort that starts empty elects
- GIVEN a three- or five-voter cohort whose members all start with empty Raft state, one of them alone first for several election timeouts
- WHEN the other members start
- THEN every report is empty, every member is admitted without a fence, and the cohort elects a leader

### Requirement: An empty start always rebuilds, and detection backs it up
r[molten.consensus.disk_loss_rebuild_entry] A reliability host whose Raft namespace holds no durable record or snapshot at start MUST start in the rebuild and never as a voter, with its durable rebuild marker as the first durable record; no operator step may be required. A set marker MUST resume the rebuild on every restart until admission and MUST survive compaction. A leader that sees a current follower report a log shorter than an index it acknowledged in the leader's term MUST stop counting that acknowledgement and notify the follower, which MUST enter a rebuild only when its own log and snapshot lack the acknowledged entry; a member that holds the entry MUST ignore the notice.

#### Scenario: A replaced disk rebuilds on a plain start
- GIVEN a three-host cohort that committed while one follower was stopped
- WHEN that follower's Raft namespace is wiped and it is started like any other start
- THEN its first durable record is the rebuild marker, it records no vote before a fence above the missed commit's term and its admission, it votes again afterwards, and no host's term or commit regresses

#### Scenario: A healthy member ignores the notice
- GIVEN a member holding the entry a notice names
- WHEN the notice arrives
- THEN the member's state and effects are unchanged

#### Scenario: A member restored from a stale backup is detected
- GIVEN a follower whose Raft namespace is replaced by a copy older than entries it acknowledged to its current leader
- WHEN it starts and fails that leader's next append
- THEN the leader stops counting the lost acknowledgement, and the follower enters its rebuild and records no vote until admitted

### Requirement: The rebuild protocol is model-checked with seeded mutants
r[molten.consensus.disk_loss_rebuild_model] `verification/tla/AspenRaftDiskLoss.tla` MUST extend the production Raft model so that every empty start, a fresh cohort's included, is in the rebuild, and one member may lose all durable state at any time. For three voters it MUST check Election Safety, Log Matching, Leader Completeness, State Machine Safety and deadlock freedom within the declared failure model exhaustively, MUST show that a cohort starting empty elects, and MUST reject the naive restart and voting before catch-up with a counterexample trace. For five voters it MUST reject a floor from a majority-intersecting subset with a counterexample trace; what is and is not checked exhaustively for five voters MUST be stated in `docs/raft-tla.md`.

#### Scenario: The naive restart is rejected
- GIVEN the model with an empty member starting as an ordinary voter
- WHEN TLC checks it
- THEN it reports a safety invariant violation with a multi-state trace

#### Scenario: A fresh cohort is not stranded
- GIVEN the model with every member starting empty and one later disk loss
- WHEN TLC checks it exhaustively
- THEN whenever a member is fenced, a quorum of members are voters, unless the loss struck while another member was not yet a voter
