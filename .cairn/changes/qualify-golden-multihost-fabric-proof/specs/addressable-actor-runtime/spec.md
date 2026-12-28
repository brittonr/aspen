## ADDED Requirements

### Requirement: Cross-host Wasm actor failover qualifies caller A with owner B-to-C-to-B progress, fencing, and offline replay
r[molten.addressable_actor.cross_host_wasm_failover_proof] Aspen MUST qualify cross-host execution of a `<50 LOC` Mantle-built `aspen-sdk` Wasm actor with explicit roles (**caller A**, initial owner **host B**, failover owner **host C**, and return to **host B**) under `kill -9` and network partition. Qualification MUST prove: (a) observed successful committed progress before failure on B, after failover on C, and after return to B; (b) exactly one committed effect per successful logical request across retries; (c) fail-closed refusal of stale-incarnation commits from an isolated or healed former owner; (d) honest `Uncertain` classification for genuinely unresolved requests; (e) live federated dataspace per-facet disconnect retraction; and (f) deterministic offline replay of a `ReplayComplete` fault capsule in `trace debug` from an empty state root with network disabled. Documentation MUST map `#15`, `#19`, `#20`, and `#31` strictly to their own remaining gates—explicitly preserving `#19`'s dormant-agent and last-effect-handle quiescence gates (`docs/open-issue-triage.md:29`) and `#31`'s native-counter external pilot obligations (`docs/external-pilot-tracker.md`) as separate gates not closed by this Wasm workload.

#### Scenario: Caller A observes progress across B-to-C-to-B failover with exactly-once commits and offline replay
- GIVEN a `<50 LOC` Mantle-built `aspen-sdk` Wasm actor hosted on B and C and invoked by caller A with `ReplayComplete` flight recording enabled
- WHEN caller A observes committed progress on B, kills B via `kill -9`, retries logical requests and observes new committed progress after failover to C, restores B and observes committed progress after return to B, and replays the captured `ReplayComplete` capsule offline from an empty state root with network disabled
- THEN every successful logical request commits exactly once, stale-incarnation writes from healed B/C are denied, unresolved in-flight requests surface `Uncertain`, and offline replay reproduces byte-identical canonical state.

#### Scenario: Unauthorized cross-host actor dial, stale incarnation, or zero-progress run fails qualification
- GIVEN an unauthenticated peer, a stale incarnation token from a healed former owner, or a run where no logical requests succeeded across one of the three lifecycle phases (before failure, after failover, after return)
- WHEN admission or failover qualification evaluates the run
- THEN unauthorized/stale mutations deny fail-closed and zero-progress runs fail qualification rather than passing vacuously on at-most-once checks.
