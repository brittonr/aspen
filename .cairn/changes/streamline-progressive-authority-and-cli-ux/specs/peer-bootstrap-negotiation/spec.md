## ADDED Requirements

### Requirement: Single-step cluster join consumes a bound durable nonce once without conferring voter authority
r[molten.peer_bootstrap.single_step_cluster_join] Aspen MUST support `cluster join <join-token>` backed by a signed `JoinToken` binding `(audience, target_endpoint, role, config_epoch, expiry, nonce)` whose nonce is reserved and consumed **durably** once before issuing credentials. Unsigned Iroh routing tickets (specifically `iroh_tickets::endpoint::EndpointTicket` and `iroh_blobs::ticket::BlobTicket`) MUST be rejected fail-closed as join credentials. Joining MUST authenticate the cluster CA and onboard the peer/learner cleanly without manual ticket shuttling, and MUST NOT confer Raft voter-promotion authority (which remains a separately admitted Raft reconfiguration step).

#### Scenario: New node joins an existing cluster once using a valid bound join token
- GIVEN a healthy cluster and a valid `JoinToken` bound to `(audience, target_endpoint, role, config_epoch, expiry, nonce)`
- WHEN node 4 executes `cluster join <join-token>`
- THEN the cluster durably consumes the nonce, provisions node 4's credentials, and onboards it as a non-voting learner without automatically promoting it to Raft voter.

#### Scenario: Concurrent double redemption, post-restart replay, unsigned ticket, wrong audience/epoch, or voter-promotion attempt denies fail-closed
- GIVEN two concurrent callers presenting the same `JoinToken`, a replay after cluster restart following nonce reservation, an unsigned `iroh_tickets::endpoint::EndpointTicket` or `iroh_blobs::ticket::BlobTicket`, a token with mismatched audience/endpoint/config_epoch, or a join token presented as Raft voter-promotion authority
- WHEN admission evaluates the token
- THEN at most one valid join succeeds, every duplicate/replayed/unsigned/mismatched attempt denies fail-closed, and voter promotion is denied unless separately authorized.
