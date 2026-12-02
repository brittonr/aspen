## Why

The live replicated Raft engine (`fabric_consistency::raft`, `raft` / `live-raft-static-v1`) admits exactly three static voters. The kernel hard-codes it: `STATIC_VOTER_COUNT = 3` and `STATIC_QUORUM_COUNT = 2` (`crates/molten-raft-core/src/model.rs`), start admission refuses any other count (`admission.rs`), and every quorum test, the recipe and cohort lowering, the reliability host, and the formal model assume three. A three-voter group survives one failure only.

On 2026-11-29 the operator decided (decision 5, D2) to extend the base engine from three to "three or five static voters", as its own change with its own tests. The production approval stays on the three-voter profile on the three real hosts. Nothing here may change that profile's behaviour, refs or receipts.

## What Changes

- Parameterize the kernel by a typed `StaticVoterCount` (three or five). The majority quorum is derived from the admitted voter set, for elections, commit, read index and repair. Start admission binds the voter count of the group's engine profile, and the effect bound grows by one send per extra peer.
- Add the five-voter profile `live-raft-static-5-v1` (implementation `live-raft-static-5-v1`). It has its own policy-gated descriptor, `live_raft_five_voter_engine_descriptor()`, with the status `policy-gated-denied-production`.
  - The descriptor stays outside `default_consensus_engine_registry()`, so the default registry, its ref and the control-registry golden do not move.
  - The shell's five-voter decision gets no policy and no approval, so it denies.
- Map each engine implementation profile to its voter count in the shell. A start plan carries the production decision of its own voter count. `is_plan_production_denial` checks a plan against that same decision.
- Lower three- or five-member cohorts and recipes onto the matching profile. The reliability host admits three or five registry peers.
- Add a five-server TLC baseline and a two-vote-quorum mutant to the production Raft campaign.

## Impact

- **Files**:
  - `crates/molten-raft-core/src/{model.rs,model/voters.rs,admission.rs,lib.rs,transition/**,tests/{mod,support,properties,steps}.rs,tests/steps/{voters,quintet}.rs}`;
  - `crates/molten-coordination-core/src/roster/{mod.rs,engine/mod.rs,engine/production/quintet.rs,tests/mod.rs,tests/config/quintet.rs}`;
  - `src/fabric_consistency/raft/{mod.rs,kernel/voters.rs,clearance.rs}` and its admission, recovery, evidence and test parts;
  - `src/fabric_consistency/raft/live_process/{mod.rs,process.rs,receipt.rs,client/history/evidence.rs,quintet/**}` and `.config/nextest.toml`;
  - `src/capability_qualification/products/control_plane/{fixture,invariants,lifecycle,scenarios}.rs`, which now name the three-voter count;
  - `src/reliability/service/{recipe.rs,recipe/{cohort,validation,tests,cohorttests}.rs,host/runtime.rs,harness/support/cohort.rs,tests.rs}`;
  - `verification/tla/{AspenRaft.tla,AspenRaftFive.cfg,AspenRaftFiveMinorityQuorum.cfg,raft-campaign.mjs}`;
  - `docs/distributed-system-fabric.md`, `docs/distributed-testing.md`;
  - `.cairn/specs/consensus/spec.md`, through the delta.
- **Testing**:
  - exhaustive quorum tests for three and five voters: every subset of votes, append acknowledgements and read acknowledgements;
  - bounded Hegel properties: duplicated and reordered votes and acknowledgements, and drawn schedules over a five-voter group;
  - four-, six- and mixed-count denials in the kernel, the shell, the recipe, the cohort and the host;
  - five distinct loopback processes: election, commit with every voter, commit with two of five down, no commit with three of five down, and restart from durable state;
  - the five-server TLC baseline and its mutant;
  - the unchanged three-voter loopback suites;
  - Clippy, Octet, the no-std plan check, the inherited Tracey debt guard, and strict Cairn.
- **Behaviour**: the three-voter profile is unchanged. Its descriptor, its decision receipt, the default engine registry and every frozen fixture keep their bytes. A five-voter group is admitted for loopback and experimental recipes only, and it is denied for production.
- **Non-claims**:
  - no five-voter environment is declared;
  - no five-voter production policy or approval exists;
  - five-process loopback runs are not cross-host evidence;
  - membership change is still unsupported.
