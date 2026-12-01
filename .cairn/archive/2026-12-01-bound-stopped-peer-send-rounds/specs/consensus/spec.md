# Consensus deltas

## ADDED Requirements

### Requirement: A stopped peer costs a live Raft send round at most its dial bound
r[molten.consensus.raft_unreachable_peer_send_bound] The live Raft Iroh transport MUST bind its local client endpoint before dialling, and MUST bound each send's dial (connect and handshake, excluding the local bind) by a dial bound derived from the admitted transport timeout and below it. Each peer's part of a send round MUST stay within the whole transport timeout. A peer that does not complete its dial within the dial bound MUST fail that send as a tolerated transport failure, recorded in effect order, without holding the round longer. A connected peer's exchange MUST keep the whole transport timeout. A peer whose dials failed twice in a row MUST NOT be dialled again until a declared redial interval has passed; its sends meanwhile fail as tolerated transport failures. Once the interval has passed, the peer MUST be dialled again. A single failed dial MUST NOT skip a peer, a completed dial MUST reset its count, and a local bind failure MUST NOT count against any peer. Reliability admission MUST deny a configuration whose redial interval plus dial bound plus heartbeat period reaches the minimum election timeout.

#### Scenario: A peer that never completes its dial ends the round at the dial bound
- GIVEN a leader whose heartbeat addresses a peer that never completes its dial and a live peer
- WHEN the executor runs the heartbeat's send round
- THEN the live peer's dial starts with the round, the round ends at the dial bound, before the transport timeout, the stopped peer's send is the one tolerated transport failure, and the live peer's send is delivered and observed.

#### Scenario: A connected peer with a slow large exchange is not cut
- GIVEN a round in which one peer dials at once but takes longer than the dial bound and less than the transport timeout to exchange
- WHEN the round runs
- THEN both sends are delivered and the slow peer is dialled again on the next round.

#### Scenario: Only two failed dials in a row skip a peer
- GIVEN a peer whose dial fails once, then completes, then fails twice in a row
- WHEN a round runs after each of those dials
- THEN every one of those rounds dials the peer, and only the round after the second consecutive failure skips it without a dial.

#### Scenario: A skipped peer is dialled again once its redial interval ends and recovers
- GIVEN a peer skipped after two failed dials
- WHEN rounds run just before its redial interval ends, and then after it, once the peer answers again
- THEN the round just before still skips it, and the later rounds dial and deliver to it.

#### Scenario: A local bind failure skips no peer
- GIVEN a peer with one failed dial and a client endpoint whose local bind then fails for two rounds
- WHEN those rounds run and the bind then succeeds
- THEN the two rounds fail their sends without dialling, and the next round dials and delivers to both peers.

#### Scenario: Admission bounds a skipped follower's silence
- GIVEN the recipe's configuration with a 10-tick transport timeout and a 20-tick election minimum
- WHEN its heartbeat is 7 ticks, and when it is 8 ticks
- THEN admission accepts the first (19.5 ticks of silence) and denies the second as `redial-not-below-election-timeout`.
