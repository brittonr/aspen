# Consensus deltas

## ADDED Requirements

### Requirement: A leader without quorum contact refuses reads it cannot complete and still appends every proposal
r[molten.consensus.raft_leader_quorum_contact] A Raft leader MUST record, in its own heartbeats, when each peer last acknowledged its term (the votes that elected it and every current-term append, read or snapshot response). While, counting itself, no quorum of voters acknowledged within one minimum election timeout rounded up to whole heartbeats, the leader is cut off and MUST refuse every new linearizable read as retryable before recording a pending read or sending a probe. A cut-off leader MUST still append every proposal it would otherwise accept at its next log index: the consensus fast path assigns a command its log position before proposing it, so a refused proposal would hand that position to a later command. The leader MUST keep its role, term, heartbeats and pending-read re-probes, and the first acknowledgements that again form a quorum MUST restore service. A leader that a quorum keeps acknowledging MUST serve as before.

#### Scenario: A leader no quorum acknowledged for an election timeout refuses reads
- GIVEN a three- or five-voter leader that committed its no-op, after which its peers stopped answering
- WHEN one election timeout of heartbeats has passed, and then one heartbeat more
- THEN a linearizable read starts at the first point, and at the second it is refused as retryable with no other effect, in the same term and role.

#### Scenario: A cut-off leader still appends a proposal at its next index
- GIVEN a cut-off three- or five-voter leader
- WHEN a proposal reaches it
- THEN it appends the proposal at its next log index.

#### Scenario: A leader a quorum keeps acknowledging is unaffected
- GIVEN a leader exactly a quorum answers on every heartbeat, through three election timeouts
- WHEN a client proposes and reads
- THEN the proposal is appended and the read completes as current.

#### Scenario: Reads refused during an outage do not delay reads after it
- GIVEN a leader that lost contact with a read pending and then refused more reads than the pending-read bound
- WHEN its followers answer its next heartbeat
- THEN contact returns, the earlier read completes, and a new read completes on its first probes.

### Requirement: A reliability host fails fast at a leader without quorum contact
r[molten.consensus.reliability_leader_quorum_fail_fast] A reliability host whose replica leads cut off from a quorum MUST refuse every public write, read and setup that needs the replica after the write fence has judged a signed write and before any replica effect, with the definite, retryable diagnostic `leader-without-quorum-contact`; writes are refused here and never proposed. A recovery's quorum-read samples MUST be refused the same way, so the recovery answers uncertain (`recovery-quorum-currentness-unavailable`) at once. An operation already awaiting the replica when the leader loses contact MUST be answered at once: a write as uncertain, because its entry may still commit, and a read as a failure, because it changes no state and was not answered.

#### Scenario: A leader left alone by a majority stop answers every operation promptly
- GIVEN a three-host cohort whose leader stayed up while both followers stopped, held for six minimum election timeouts under four concurrent clients
- WHEN the clients write and read through the leader
- THEN no operation waits more than half its deadline once the leader noticed, only writes accepted before it noticed are uncertain, and every operation sent once it noticed is refused with `leader-without-quorum-contact`.

#### Scenario: The leader serves again once its followers return
- GIVEN that cohort after the outage
- WHEN both followers restart
- THEN recovery and a linearizable read answer within the recovery bound; when each restarted follower hears the leader before its election timer fires, the leader serves them in the term it led before the outage.
