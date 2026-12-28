## ADDED Requirements

### Requirement: Coordination primitives and job ownership run on replicated Raft with linearizable reads and explicit Lease denial
r[molten.coordination.replicated_raft_backend] Aspen MUST back `molten-coordination-core` primitives (locks, leases, semaphores, barriers, service registries) and Job DAG ownership with a live replicated Raft state machine (`ReplicatedCoordinationBackend` in `crates/molten-raft-shell/src/coordination/`) supporting `molten-raft-core`'s `ReadMode::Linearizable` and `ReadMode::LocalStale` with automatic leader failover, while explicitly denying `ReadMode::Lease` (`Retryable`/unsupported without admitted timing assumptions per `.cairn/specs/consensus/spec.md:101-112` and `crates/molten-raft-core/src/transition/client.rs:54`). The legacy single-process `raft_control_plane` MUST remain explicitly labeled local-only (`local-committed` / `local-stale`, denying `linearizable`) and MUST NOT silently substitute for replicated coordination.

#### Scenario: Lock and lease state survives leader kill with linearizable readback
- GIVEN a 3-node replicated coordination group where client A acquires a fenced lease on key `k`
- WHEN the current leader is killed, a new leader is elected, and client B issues a `ReadMode::Linearizable` read and competing lock acquire
- THEN client B observes client A's active fenced lease and is denied until expiry or authorized release.

#### Scenario: Stale fencing token and unsupported ReadMode::Lease are denied
- GIVEN client A holding an expired lease token from term `T` after client B acquires a new lease in term `T+1`, and a caller requesting `ReadMode::Lease`
- WHEN the replicated coordination backend evaluates both requests
- THEN the stale fence token is rejected deterministically and `ReadMode::Lease` denies cleanly without inventing timing assumptions.
