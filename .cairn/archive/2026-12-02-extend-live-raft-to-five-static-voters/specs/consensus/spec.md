# Consensus deltas

## ADDED Requirements

### Requirement: Live Raft admits exactly three or five static voters per profile
r[molten.consensus.live_raft_static_voter_counts] Each live replicated Raft engine profile MUST bind one static voter count: `live-raft-static-v1` binds three voters and `live-raft-static-5-v1` binds five. Elections, commit, linearizable reads and repair admission MUST use the strict-majority quorum of the admitted voter set. Start admission MUST deny a membership whose size differs from its profile's count, and every step MUST deny a state whose voter set holds neither count. The shell MUST deny any other implementation profile, and a peer message from a group bound to the other profile MUST be denied as a substituted group binding. The three-voter profile's behaviour, its descriptor and decision receipt, the default engine registry, and every frozen fixture MUST stay byte-identical. The five-voter engine MUST have its own `policy-gated-denied-production` descriptor outside the default engine registry. The shell MUST decide its production admission with no policy and no approval, and every start or recovery plan MUST carry the decision of its own voter count. Recipes, live cohorts and reliability hosts MUST admit three or five members only.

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
