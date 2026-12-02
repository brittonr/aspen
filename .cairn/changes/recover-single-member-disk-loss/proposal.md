## Why

The operator plans to admit Aspen's live Raft coordination service (`raft` / `live-raft-static-v1`) to production for `onix-home-lan-3vm-v1`: three guests, one per physical host, with static three-voter membership. An external review of R6 (`249e20feb`) ranked **disk loss** first among the risks: membership is static, so one member whose durable Raft state is lost leaves two of three voters for good, and the only reset on record is wiping all three members (a new cohort incarnation).

Restarting the wiped member with empty state is not a fix; it is unsafe:

- **Double votes.** The empty member can grant a vote in a term in which its lost incarnation already voted, so two candidates can each win that term.
- **Lost acknowledgements.** Its lost incarnation's acknowledgements may have completed the commit quorum of entries. With an empty log it grants votes to any candidate, so it can help elect a leader that lacks a committed entry, and that leader overwrites it.

That naive restart is also the default path: the coordination service starts on its own after a disk replacement, and today a reliability host whose Raft namespace is empty starts as an ordinary voter. A procedure that depends on an operator running a command first is not acceptable, so the start itself must fail closed.

## What Changes

- **Empty start fails closed (shell).** A member whose Raft namespace holds no durable state at start cannot tell a fresh cohort's first start from a replaced disk. It never starts as a voter: every live start that persists Raft state plans through `RedbReplicaPort::plan_start`, which over an empty namespace makes a `raft-rebuild-marker-v1` record durable first and starts the member in the rebuild below. The reliability host, the collaboration-scope runtime and the capability-qualification fixture all start through it; there is no operator command.
- **Rebuild protocol (Raft core, new module).** The rebuilding member does not change membership or touch the other members:
  - **Floor.** It grants no vote or pre-vote, starts no election and sends no acknowledgement. It sends a term-only `RecoveryQuery` to every other voter, under a round ref unique to this start, until it holds a `RecoveryReport` from **every** other voter. The highest reported term is the floor; every term its lost incarnation acted in is at most the floor.
  - **Truthful answers.** Every member, rebuilding or not, answers a term-only query with its term and log extent, so a rebuilding member reports "rebuilding, empty" as it is. A rebuilding member does not answer a storage-fault recovery query, whose answer is log evidence.
  - **Fresh cohort.** When no report shows a log entry or snapshot, nothing was ever committed, so the member is a voter at once: in its own term when the floor is 0, else one term above the floor with no vote. A cohort whose members all start empty (the operator's full-cohort reset) therefore elects normally, even when one member starts first and alone.
  - **Fence.** Otherwise it durably moves to the fence term `max(floor, term) + 1` with no vote, and queries every peer at that term. That ends every older term, so the next leader is elected without its vote.
  - **Catch-up.** It follows leaders of the fence term or later as an ordinary follower, through appends and snapshot installs. It still grants no vote and starts no election.
  - **Admission.** Once its commit index covers an entry of a term at or above the fence, its log holds every entry ever committed with its lost acknowledgements. It is an ordinary voter again, voting only in terms above the floor.
  - A restart during the rebuild resumes it from the floor phase with its durable term and log.
- **Backstop detection.** A leader whose follower answers an append with a log shorter than an index it acknowledged in the leader's term sends it `RebuildRequired`. The member checks the claim against its own log and enters a rebuild only when it lacks the entry. This catches a member restored from a stale backup, which an empty-start check cannot see; that case is outside the declared failure model, and detection does not prevent a vote granted before the notice arrives.
- **Formal model.** `verification/tla/AspenRaftDiskLoss.tla` extends `AspenRaft.tla`: every empty start, the first one included, is in the rebuild, and one member may lose its disk at any time. It checks the Raft safety invariants and `RebuildCanFinish` (deadlock freedom within the declared failure model), a reachability witness that a fresh cohort elects, and seeded mutants: the naive restart, voting before catch-up, and a floor from a majority-intersecting subset of five voters.
- **Tests.** Core unit tests and bounded Hegel properties for three and five voters, after a wipe and from an all-empty cohort. Shell tests for the empty start, marker reopen and compaction, and the codec. Multi-process reliability-harness scenarios: a wiped member started plainly rebuilds, votes only after its fence and catches up; a cohort that starts empty elects with one host alone first; a member restored from a stale backup is detected.
- **Docs.** `docs/raft-tla.md`, `docs/distributed-system-fabric.md`, and the operator procedure in `docs/nixos-service-module.md`.

## Impact

- **Files:**
  - `crates/molten-raft-core/src/{model,transition,tests}/diskloss*`, small edits to `model/{input,output,status}.rs`, `transition.rs`, `transition/{election,message,rejoin,validation,wire}*`;
  - `src/fabric_consistency/raft/{executor,durability,parts/{canonical,recovery},evidence}`;
  - `src/reliability/service/{setup/launch.rs,host/probe.rs,harness}`, `src/collaborationscope/native/runtime/config/startup.rs`, `src/capability_qualification/products/control_plane/replica/assembly.rs`;
  - `verification/tla/AspenRaftDiskLoss*.{tla,cfg}`, `verification/tla/raft-campaign*.mjs`;
  - `docs/raft-tla.md`, `docs/distributed-system-fabric.md`, `docs/nixos-service-module.md`.
- **Wire and durable format:** one new peer message, `RebuildRequired`, and one new durable record, `raft-rebuild-marker-v1`. Members without this change drop the message as undecodable and count it; they never send it. A store without the record reads as before.
- **Behaviour:**
  - A healthy cohort with durable state is unchanged.
  - Every empty start, a fresh cohort's included, waits for a term-only report from every other voter before it votes. A fresh cohort therefore needs all members up before its first election, and a five-voter fresh start waits on its slowest member.
  - A rebuild after a disk loss costs one election, at the fence term.
  - In three voters the rebuild needs both other members. If a second member fails, the cohort stays unavailable until it returns, but never becomes unsafe.
- **Non-claims:**
  - Losing the state of more than one member at a time is out of scope, and so is a member restored from a stale backup; detection catches the latter only best-effort.
  - Membership change, Byzantine storage and partial (torn) loss are out of scope. Partial loss is the storage-fault recovery of `recover-from-storage-faults`.
  - The model is finite-model evidence, not a proof of the Rust code.
