# Consensus deltas

## ADDED Requirements

### Requirement: Pending reads are probed again until they complete
r[molten.consensus.raft_pending_read_reprobe] A Raft leader MUST send the `ReadProbe` of each pending current-term linearizable read again on every heartbeat, to each voter that has not acknowledged it, within the step's admitted effect bound, until the read completes or the term ends. A probe or acknowledgement lost to a partition MUST NOT keep a read pending once a quorum is reachable again.

#### Scenario: A read whose probes were lost completes once a follower answers
- GIVEN a leader whose pending read's probes reached no follower
- WHEN a heartbeat fires and a follower acknowledges the repeated probe
- THEN the read completes as current, and a new read under its request ref starts instead of being refused.

#### Scenario: Re-probes stay within the effect bound and skip voters that acknowledged
- GIVEN a three-voter leader at the minimum effect bound with three pending reads, and a five-voter leader with a read one voter acknowledged
- WHEN each heartbeat fires
- THEN the first heartbeat's probes fill exactly the effects its appends and timer leave, in request-ref order, and the second's go only to the voters that have not acknowledged.

#### Scenario: The leader survives a majority stop
- GIVEN a three-member cohort whose leader stayed up while both followers stopped
- WHEN the followers restart and rejoin its term
- THEN every member becomes quorum-ready again.

### Requirement: Each recovery reads under fresh request refs
r[molten.consensus.reliability_recovery_read_refs] A reliability host MUST take the quorum-read samples of each recovery under request refs that no earlier recovery of that host process used, so that an earlier recovery's read still pending at the leader cannot refuse a later recovery and a late acknowledgement for it cannot count toward one.

#### Scenario: A surviving leader recovers after its followers restart
- GIVEN a three-host cohort whose leader answered a recovery as uncertain while both followers were down
- WHEN the followers restart and rejoin the leader's term
- THEN a later recovery through the leader answers ready, in the term the leader led before the outage.

#### Scenario: Recovery rounds and samples never share a ref
- GIVEN three recovery rounds of three samples each
- WHEN the host derives each sample's request ref
- THEN all nine refs differ.
