# Consensus deltas

## ADDED Requirements

### Requirement: Unchallenged probes report the observed leader
r[molten.consensus.reliability_probe_leader] A reliability host MUST answer an unchallenged public probe with its current Raft term and, once it observes one, the leader it observes. A challenged probe MUST carry neither. Both answers are advisory and unsigned and MUST NOT be taken as evidence. A response without the leader MUST still parse.

#### Scenario: Only an unchallenged probe carries the leader
- GIVEN a host that observes a leader
- WHEN it answers an unchallenged and a challenged probe
- THEN only the unchallenged answer names the term and the leader.

#### Scenario: Earlier responses still parse
- GIVEN a response serialized without the leader
- WHEN a client parses it
- THEN it parses with no leader, and a response with the leader round-trips.

### Requirement: Forwards that send nothing are pre-effect denials
r[molten.consensus.reliability_pre_effect_routing] A reliability host that is not the leader MUST answer a public operation it cannot forward, because it observes no admitted leader, records itself as leader, or cannot open a connection to the leader it observes, as a definite pre-effect denial (`fail` with `pre_effect_denial`), with the diagnostic `leader-not-observed`, `leader-not-current` or `leader-unreachable`. A forward lost after its connection opened MUST stay uncertain. Replay checks MUST NOT count such a routing denial as a judged replay.

#### Scenario: A follower without a leader denies before any effect
- GIVEN a follower that observes no leader, an unadmitted leader, or itself as leader
- WHEN a signed write arrives
- THEN it answers `fail` with `pre_effect_denial`, which the client accepts as a conformant denial.

#### Scenario: A forward to a dead leader denies before any effect
- GIVEN a follower that still observes a leader whose endpoint refuses connections
- WHEN it forwards an operation
- THEN it answers `fail` with `pre_effect_denial` and `leader-unreachable`, while a forward lost after its connection opened answers `info`.
