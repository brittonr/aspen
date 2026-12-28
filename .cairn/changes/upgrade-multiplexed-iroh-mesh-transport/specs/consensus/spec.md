## ADDED Requirements

### Requirement: Live Raft durability group-commits in RedbDurableStateAdapter and fans out fast-path sends concurrently
r[molten.consensus.raft_group_commit_and_pipelined_fanout] Aspen's `RedbDurableStateAdapter` (`crates/molten-runtime-shell/src/durability/`) and `RedbReplicaPort` (`crates/molten-raft-shell/src/raft/`) MUST commit a Raft step's hard-state update, log mutations, and commit-index advancement as one atomic `MachineLoss` durable batch transaction before releasing outbound network `Send` effects or client acknowledgements, and MUST support bounded group-commit coalescing of concurrent proposals arriving while an fsync is in flight while keeping volatile `PreVote` rounds unpersisted and preserving disk-loss recovery durability semantics. `FastPathService::run_effects` MUST dispatch peer `NodeEffect::Send` envelopes concurrently across peers with bounded per-peer timeouts strictly as an implementation improvement without altering fast-path H1/H3 admission gates.

#### Scenario: Single atomic batch survives crash prefix and preserves volatile pre-vote
- GIVEN a live Raft replica applying a step that updates term/vote, appends entries, and advances commit index, plus a separate volatile `PreVote` round
- WHEN `RedbReplicaPort` persists the step and a simulated crash occurs before or after the single fsync commit
- THEN recovery observes either the complete prior durable state or the complete new durable state with zero torn log/hard-state combinations and zero persisted pre-vote rounds.

#### Scenario: Slow follower does not serialize fast-path sends to healthy peers
- GIVEN a 5-voter fast-path consensus group where one peer drops packets until its dial/send timeout
- WHEN `FastPathService` dispatches a quorum round of `NodeEffect::Send` effects
- THEN the remaining healthy peers receive their envelopes concurrently and reach fast quorum without waiting for the stalled peer's timeout, while production admission remains governed separately by H1/H3.
