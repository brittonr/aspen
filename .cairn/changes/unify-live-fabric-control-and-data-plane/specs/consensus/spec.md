## MODIFIED Requirements

### Requirement: Live Raft admits exactly three or five static voters per profile
r[molten.consensus.live_raft_static_voter_counts] Each static live replicated Raft engine profile MUST bind one static voter count: `live-raft-static-v1` binds three voters and `live-raft-static-5-v1` binds five. Elections, commit, linearizable reads and repair admission MUST use the strict-majority quorum of the admitted voter set. For those static profiles, start admission MUST deny a membership whose size differs from its profile's count, and every step MUST deny a state whose voter set holds neither count. The shell MUST deny any unregistered implementation profile, and a peer message from a group bound to another profile (including `live-raft-dynamic-v1`) MUST be denied as a substituted group binding. The three-voter profile's behaviour, its descriptor and decision receipt, the default engine registry, and every frozen fixture MUST stay byte-identical. The five-voter engine MUST have its own `policy-gated-denied-production` descriptor outside the default engine registry. The shell MUST decide its production admission with no policy and no approval, and every start or recovery plan for a static profile MUST carry the decision of its own voter count. Static recipes, static live cohorts and static reliability hosts MUST admit three or five members only.

#### Scenario: Quorums are strict majorities for both counts
- GIVEN a three- or five-voter group
- WHEN every subset of peers grants its vote, acknowledges an append, or acknowledges a read probe, in any order and with duplicates
- THEN the candidate leads, the leader commits, or the read completes exactly when the distinct acknowledgers plus the leader reach the majority quorum
- AND any two quorums of the same count intersect.

#### Scenario: Unadmitted and mixed voter counts are denied
- GIVEN a membership of four or six voters, five voters under the three-voter profile, or three voters under the five-voter profile
- WHEN the kernel, the shell, the recipe, the cohort or the reliability host admits it
- THEN admission denies and names the required count
- AND an unregistered implementation profile is denied.

#### Scenario: Five distinct processes tolerate two failures and stop at three
- GIVEN five distinct replica processes of the five-voter profile on the loopback transport
- WHEN node A is elected and commits, two voters crash and node A proposes again, then a third voter crashes and node A proposes once more
- THEN the second request commits with a quorum of the three survivors
- AND the third request is logged but not committed
- AND after every process crashes and restarts from its own durable store, the group re-elects, keeps the committed prefix, and commits a new request on every voter.

#### Scenario: The five-voter engine is never production-admitted here
- GIVEN the five-voter descriptor and the shell's five-voter decision
- WHEN a start plan is made, or a three-voter policy and approval are presented for the five-voter descriptor
- THEN the decision denies
- AND the plan carries its own denial receipt, distinct from the three-voter receipt, and the default engine registry does not list the five-voter engine.

#### Scenario: The formal model checks five voters
- GIVEN the production Raft TLC campaign
- WHEN it runs the five-server baseline with a quorum of three and the five-server mutant with a quorum of two
- THEN the baseline exhausts its bounded state space without a violation
- AND the mutant violates `ElectionSafety` with a causal trace.

#### Scenario: Dynamic-profile peer message is denied by static profiles as a substituted group binding
- GIVEN a `live-raft-static-v1` (three-voter) or `live-raft-static-5-v1` (five-voter) group
- WHEN ingress receives a peer message bound to `live-raft-dynamic-v1`
- THEN ingress denies it fail-closed as a substituted group binding and the static three-voter descriptor, decision receipt, and default engine registry remain byte-identical.

## ADDED Requirements

### Requirement: Default-denied dynamic Raft profile supports single-server reconfiguration and Multi-Raft multiplexing
r[molten.consensus.dynamic_membership_and_multiraft] Aspen MUST register a separate default-denied dynamic Raft profile (`live-raft-dynamic-v1`, status `policy-gated-denied-production`, outside the default engine registry) implementing single-server membership change (Raft dissertation §4.1) with staged non-voting learner catch-up (`AddLearner` → durable `iroh-blobs` snapshot + log tail → single-voter `PromoteVoter` or `RemoveVoter`). A newly elected leader MUST commit at least one entry in its own current term before proposing any membership change (appending its no-op alone is insufficient); at most one uncommitted configuration entry MUST be permitted in flight; each configuration entry MUST carry a durable canonical `(config_epoch, config_ref)`; every in-flight `PreVote`, `RequestVote`, `AppendEntries` commit, and `ReadProbe` round MUST bind its active `config_ref` and MUST cancel/restart or re-evaluate whenever a configuration entry is appended, truncated, or replaced by a snapshot so zero stale quorum credit survives; effective membership MUST reconstruct deterministically from the snapshot boundary configuration PLUS any retained log suffix configuration entries; and disk-loss recovery (`recover-single-member-disk-loss`) MUST preserve both the all-empty bootstrap case (admitting immediately, keeping initial term if all reports are initial term else moving durably with no vote to `max(own_term, max_reported_term) + 1`) AND the nonempty-history rule: after gathering fresh post-loss reports from every other voter in the authoritative committed configuration `C_auth` (advancing `C_auth` past a removed voter ONLY upon quorum or verified snapshot-boundary proof of committed removal), the rebuilding member MUST durably move with no vote to fence term `max(own_term, max_reported_term) + 1` (strictly one above), follow only leaders of that fence term or later, become a voter again only once `commit_index` covers an entry of a term at or above the fence term, and resume from its floor phase on any restart before admission. A single node daemon MUST multiplex multiple isolated Raft groups by `(group_id, profile_id, generation)` over `IrohPeerMesh` (`molten/mesh-pool/2`) and namespaced Redb tables.

#### Scenario: Dynamic single-server 3-to-4-to-5-to-4-to-3 reconfiguration preserves safety across pre-vote, restart, and fence-term disk-loss recovery
- GIVEN a live `live-raft-dynamic-v1` 3-voter group whose leader has committed a current-term entry (plus a separate all-empty bootstrap cohort)
- WHEN authorized single-server reconfigurations step `3 → 4 → 5 → 4 → 3` (each voter add/remove producing a distinct committed `config_ref`) across pre-vote, snapshot+suffix restore, restart, and nonempty disk-loss rebuild with proven committed removal of voter 1 (including a restart before admission)
- THEN the empty bootstrap cohort elects cleanly, quorum safety and linearizability hold across every transition, and the rebuilding voter durably fences at `max(own_term, max_reported_term) + 1` with no vote, resumes its floor phase on restart, and re-enters voting only after committing an entry at or above the fence term.

#### Scenario: Premature reconfiguration, stale quorum credit, premature old-floor/subset rebuild, or static-profile crossover denies fail-closed
- GIVEN a newly elected leader that has appended but not committed its current-term entry, an overlapping configuration proposal, a truncated configuration entry with prior-config ACKs, a rebuilding voter offered either a subset floor without proof of committed removal OR an equal-term fence/old-floor catch-up without a fence-term commit, or a peer message claiming `live-raft-static-v1`
- WHEN the kernel, Warpspec/TLA+ mutant check, or ingress evaluates each case
- THEN premature/overlapping reconfigurations and mixed-profile frames deny fail-closed, stale quorum credit is discarded, and Warpspec/TLA+ emits counterexamples for premature reconfiguration, stale quorum credit, and premature rebuild admission (both subset floor and pre-fence-term voting).
