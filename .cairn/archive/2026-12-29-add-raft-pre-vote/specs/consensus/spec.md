# Consensus deltas

## ADDED Requirements

### Requirement: An election timeout starts a pre-vote round, and only a quorum of pre-votes starts an election
r[molten.consensus.raft_pre_vote] When the election timer of a running Raft voter that is not recovering fires, the voter MUST NOT change its term or vote. It MUST instead open a pre-vote round for the term after its current one and send every other voter a `PreVote` carrying that term, its last log index and term, and the round's ref, in the same envelope, admission and transport authentication as every other Raft message. A voter that receives a `PreVote` MUST answer with a `PreVoteResponse` echoing the term and round ref, and answering MUST change none of its state: no recipient adopts a pre-vote's term. A voter MUST grant a pre-vote only if it could vote in that term as a `RequestVote` judges it (it is not recovering, any vote fence has passed, the term is not below its current term, and in its current term it has voted for no candidate or for the pre-candidate), the pre-candidate's log is at least as up to date as its own, and it holds no fresh leader other than the pre-candidate (`molten.consensus.raft_leader_stickiness`). Only grants of the open round, the pre-candidate's own included, that reach a quorum MAY start the real election, which raises the term by one, votes for the pre-candidate, persists both before any `RequestVote` leaves, and sends `RequestVote` to every voter. A refused or unanswered round MUST leave term, vote, log and commit unchanged, and the next election timeout opens a new round. A response whose term or round ref does not name the open round, or that arrives after the round closed (the real election started, the replica heard from a current-term leader, or its term changed), MUST be ignored. A member built before pre-vote refuses both new records, so a mixed cohort fails closed: an older member never answers a pre-vote, and a newer one never starts an election without a quorum of them.

#### Scenario: A failed pre-vote round persists nothing
- GIVEN a three- or five-voter group whose leader every other voter still hears
- WHEN a follower's election timer fires and every other voter refuses its pre-vote
- THEN the follower's term and vote are unchanged, no step planned a write, and its next timeout opens another round in the same term.

#### Scenario: A quorum of pre-votes starts the real election
- GIVEN a three- or five-voter group whose other followers' leader contact lapsed
- WHEN a follower's grants, its own included, reach a quorum
- THEN the grant that completes the quorum persists the next term and a vote for itself first and sends `RequestVote` for that term to every peer; a grant short of the quorum plans nothing, and a grant after the election started changes nothing.

#### Scenario: Stale pre-vote responses are ignored
- GIVEN a pre-candidate with a granted response in hand
- WHEN the response reaches it after a later round opened, with a term that is not the round's, or after a current-term leader closed the round
- THEN the pre-candidate changes nothing and plans nothing.

#### Scenario: A pre-vote never changes persistent state
- GIVEN bounded drawn schedules of timeouts, lapses, heartbeats, proposals, reads and pre-votes delivered, reordered, duplicated or dropped in three- and five-voter groups
- WHEN a timeout, lapse, `PreVote` or `PreVoteResponse` is applied
- THEN term, vote, log, commit and snapshot are unchanged and no write is planned, except for the grant that completes a quorum, which starts the election in the next term with a vote for itself; answering a `PreVote` changes no state at all.

#### Scenario: A pre-vote from a less up-to-date log is refused
- GIVEN a voter whose log is ahead of a pre-candidate's and whose leader contact lapsed
- WHEN the pre-candidate's pre-vote reaches it
- THEN it refuses.

#### Scenario: A recovering participant refuses every pre-vote
- GIVEN a participant whose rejoin is still recovering
- WHEN a pre-vote reaches it
- THEN it refuses without changing state.

#### Scenario: A pre-vote for a term the voter cannot vote in is refused
- GIVEN a voter whose current term is above the pre-vote's term, or equals it with a vote for another candidate
- WHEN the pre-vote reaches it
- THEN it refuses without changing state; a voter at that term whose vote is free or already the pre-candidate's, or a voter at an earlier term whatever its vote there, grants it.

### Requirement: A voter that hears a current leader refuses pre-votes
r[molten.consensus.raft_leader_stickiness] A voter MUST refuse a pre-vote while it holds a fresh leader other than the pre-candidate. A follower holds one from the moment a current-term `AppendEntries`, `ReadProbe` or `InstallSnapshot` from its leader reaches it until its election timer next fires, its term changes, it grants a vote, it restarts, or its shell reports that the minimum election timeout passed without leader contact (`ReplicaEvent::LeaderContactLapsed`). The shell arms every election timer for at least the profile's minimum election timeout, so a voter grants a pre-vote only if it has not heard from a current leader within that timeout. A leader holds itself while it has quorum contact (the leader quorum contact requirement, `molten.consensus.raft_leader_quorum_contact`); a leader cut off from a quorum judges a pre-vote on the log alone and keeps its role and term until a real election's higher term reaches it. A candidate holds none. While a quorum of voters, the leader included, keeps hearing a leader that holds quorum contact, no other member's timeout, restart or rejoin can raise the term.

#### Scenario: A pre-vote is refused while the leader is fresh and granted after the election timeout
- GIVEN a three- or five-voter group whose leader committed its no-op and whose followers heard its heartbeat
- WHEN one follower's election timer fires and its pre-vote reaches the leader and the other followers
- THEN all refuse; a follower whose own timer then fired, or whose leader contact lapsed, grants it, without changing its state.

#### Scenario: A cut-off leader judges a pre-vote on the log alone
- GIVEN a three- or five-voter leader that refused a pre-vote while it held quorum contact
- WHEN one election timeout of heartbeats passes with no acknowledgement and the pre-vote reaches it again
- THEN it grants and stays leader in its term.

#### Scenario: A follower restarting while the leader keeps its quorum raises no term
- GIVEN a three-host reliability cohort whose leader commits with one slow follower, and a third member whose election timer fires before each of the leader's heartbeats
- WHEN the third member joins, runs for a dozen of its election timeouts, stops, restarts and runs again
- THEN every member reports the leader's original term and the leader commits a write fenced to it.

#### Scenario: A lone timeout in the fast-path simulation raises no term
- GIVEN the executed fast-path world with three replicas after `node-0` leads view 1
- WHEN `node-1` times out while `node-2` still hears `node-0`
- THEN `node-2` refuses the pre-vote, no frame of term 2 other than the pre-vote's is delivered, and no fast decision leaves view 1.

#### Scenario: The model keeps a rejoining member from raising the term
- GIVEN `AspenRaft.tla`'s rejoin scenario with three and with five voters, where a leader holding quorum contact is heard by every other member and one member restarts, times out and opens pre-vote rounds at will
- WHEN TLC exhausts the bounded graph
- THEN `RejoinKeepsTerm` and every Raft safety invariant hold, and the same scenario fails `RejoinKeepsTerm` when pre-votes are granted without stickiness or a timeout starts the election at once.
