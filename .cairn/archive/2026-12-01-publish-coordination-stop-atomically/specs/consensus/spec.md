# Consensus deltas

## ADDED Requirements

### Requirement: Coordination control documents are published atomically and read tolerantly
r[molten.consensus.coordination_stop_publication] The coordination service's control documents in its state root (the operator stop request, the host's active state and its endpoint descriptor) MUST be published by atomic replacement, so that a concurrent reader observes either the previous or the new complete document and never a truncated or partly written one. The serving host's stop-request poll MUST treat a request that does not parse as no request for that poll instead of failing, MUST honor a complete request only when it names the host's own process instance under the current grant, and MUST report a request that stays unparseable for a bounded number of consecutive polls.

#### Scenario: A reader holding the previous document keeps it whole
- GIVEN a stop request published in the state root and a reader that opened it
- WHEN the request is replaced
- THEN the reader reads the whole previous request, and the leaf holds the whole new one.

#### Scenario: A torn stop request does not stop or fail the host
- GIVEN a host polling for a stop request
- WHEN it finds the request empty or partly written, and then complete for its own instance
- THEN the torn polls report no request without an error, and the complete request stops the host.

#### Scenario: Another instance's request is ignored
- GIVEN a complete stop request for an earlier process instance under the same grant
- WHEN the current host polls
- THEN it keeps serving.

#### Scenario: A request that stays unparseable is reported
- GIVEN a stop request that does not parse
- WHEN the host polls it for the bounded number of consecutive polls
- THEN the last poll fails with the parse error, and an absent request in between starts the count again.
