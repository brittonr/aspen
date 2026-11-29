## Context

`molten-raft-core` fixed its group size in two constants, `STATIC_VOTER_COUNT = 3` and `STATIC_QUORUM_COUNT = 2`. They were used as follows:

- start admission (`validate_membership`) and every step's state validation compared the voter set with the voter count;
- the election, commit (`highest_quorum_index`), read-index and repair-admission rules compared acknowledgements with the quorum;
- the rejoin round treated "every peer reported" as `STATIC_VOTER_COUNT - 1`;
- the shell's quorum evidence, the three-process harness and the control-plane qualification product used both constants;
- the reliability recipe (`nodes: [NodeInput; 3]`), the live cohort (`members: [Member; 3]`) and the reliability host (`peers.len() != 3`) fixed three members;
- the TLC model took `Server` and `QuorumCount` as constants, but every configuration named three servers.

The pure recovery reconciler in `molten-core` (`consensus_recovery`) already derives its quorum from the voter set.

Operator decision 5 (D2, 2026-11-29) extends the engine to "three or five static voters" as its own change. The production approval stays on the three-voter profile and the three real hosts. Production-admission work (`admit-live-raft-production-cohort`) binds the default engine registry and the three-voter descriptor.

## Decisions

### Decision: A typed voter count; the quorum comes from the admitted voter set

**Choice:** Replace the two constants with `StaticVoterCount { Three, Five }` (`model/voters.rs`), with the public `voters()` and `quorum()` (strict majority) as `u32`, the collection-length constants `THREE_STATIC_VOTERS` and `FIVE_STATIC_VOTERS`, and `StaticMembership::voter_count()`. The `usize` helpers (`quorum_count()`, `minimum_step_effects()`) stay crate-private, so the kernel's public API carries no `usize`. The shell adds `admitted_voter_count` and `majority_of` for collection lengths.

- `validate_membership` takes the count from its `MembershipBinding`.
- `validate_profile` takes the count, and requires one effect slot per extra peer. The three-voter minimum is unchanged at 6; five voters need 8.
- State validation admits a voter set of either count.
- Elections, commit, reads and repair compare with `membership.quorum_count()`. The rejoin round completes when `voters - 1` peers have reported.

The `ReplicaState`, profile and wire shapes gain no field.

**Rationale:** Membership is static inside a group, so the admitted voter set already determines the quorum. Every step re-validates it, so a step can never see a third size. No canonical value changes, so three-voter refs, receipts and fixtures keep their bytes. The voter count lives in the group's engine implementation profile, which the canonical group binding already hashes.

### Decision: The five-voter engine is its own profile, outside the default registry

**Choice:** Add `CONSENSUS_PROFILE_VERSION_LIVE_RAFT_FIVE` and `LIVE_RAFT_FIVE_VOTER_IMPLEMENTATION_ID` (`live-raft-static-5-v1`), and a new descriptor file, `roster/engine/production/quintet.rs`. Its `live_raft_five_voter_engine_descriptor()` has status `policy-gated-denied-production`, five-process loopback evidence only, and the caveat `five-static-voters`.

The descriptor is **not** added to `default_consensus_engine_registry()`. Adding it would change the default registry's `registry_ref`. The control-registry golden (`src/raft/control/golden.rs`) folds that ref into `GOLDEN_REGISTRY_DIGEST`, and the three-voter production work binds the registry state. The integration owner chose this option: the shared registration list stays untouched.

**Rationale:** The production decision takes a descriptor, not a registry, so the five-voter descriptor works the same way without registration. Registry admission of `live-raft-static-5-v1` reports it as unregistered and denies, which is fail-closed.

### Decision: Each plan carries the production decision of its own voter count

**Choice:** The shell's `voters.rs` maps each implementation profile to its count (`implementation_voter_count`) and back (`voter_count_implementation_profile`). `production_admission_decision_for(count)` behaves as follows:

- for three voters, it returns the unchanged registered decision;
- for five voters, it decides the five-voter descriptor with no policy and no approval, so it denies.

Start and recovery plans take the decision of their membership's count. `is_plan_production_denial` compares a plan with that same decision, so a five-voter plan that carries the three-voter receipt, or the reverse, is refused. `is_production_denial`, which has no plan, still binds the three-voter decision only.

**Rationale:** This keeps the three-voter decision receipt identical. A five-voter plan cannot borrow the three-voter receipt, and a five-voter group can never reach production here. Readiness reporting and readiness-proof import (owned by the production-admission slices) still bind the three-voter denial. A five-voter readiness proof therefore names a denial that is not its own engine's. It is still a denial, so it never claims production.

### Decision: Recipes, cohorts and hosts admit three or five members, and the count selects the profile

**Choice:**

- `recipe::Input.nodes` and `cohort::Description.members` become vectors. The JSON is identical, because Serde writes a fixed array and a vector the same way.
- The recipe requires exactly the voter count of the group's engine profile.
- A cohort of three members lowers onto `live-raft-static-v1`, and a cohort of five onto `live-raft-static-5-v1`. Any other size is denied.
- `HostAdmission` admits three or five distinct registry peers.

**Rationale:** The member count is the only new operator input, and the profile follows from it unambiguously. Three-member documents and their derived grants are byte-identical to before.

### Decision: A separate five-process loopback harness

**Choice:** Add `live_process/quintet/` with its own child entry test, `distinct_five_voter_child`, spawned through `ChildGuard::spawn_entry`. It runs five distinct processes with their own Redb roots on the loopback Iroh transport. Before any crash, node A waits until every peer has acknowledged the first request, so no crashed peer leaves a connection to node A in flight:

1. node A is elected and commits with every voter;
2. D and E are SIGKILLed, and node A still commits with a quorum of A, B and C, which the commit evidence names;
3. C is SIGKILLed, and node A's next request is logged but not committed after a heartbeat retry;
4. A and B are SIGKILLed, every process restarts in recovery mode and rejoins, node A is re-elected, and a new request commits on every voter, which keeps the committed prefix.

The three-voter harness is unchanged apart from naming its count.

**Rationale:** Real process crashes exercise durable restart and transport loss to dead peers, which an in-process partition flag cannot.

### Decision: Five servers in the TLC campaign

**Choice:** Add `AspenRaftFive.cfg`, a five-server baseline with quorum 3, two terms, one log entry, one message in flight, and no duplicates or restarts. Also add `AspenRaftFiveMinorityQuorum.cfg`, the same bounds with quorum 2, which must violate `ElectionSafety`. Register both in `raft-campaign.mjs`.

**Rationale:** The model already takes `Server` and `QuorumCount` as constants. The bounds are smaller than the three-voter baselines' so that five servers stay exhaustive within the campaign's run timeout. Symmetry reduction over `Permutations(Server)` applies.

## Risks / Trade-offs

- Five-process runs on one host do not show cross-host behaviour. The change claims loopback evidence only.
- A send to a crashed peer waits up to one transport timeout, so the five-process test takes longer than the three-process one.
- The five-server TLC baseline is narrower than the three-server baselines (two terms, no restarts or duplicates). Restart and duplicate safety are still checked at three servers, and the kernel's five-voter Hegel schedules cover drop, duplicate and reorder.
