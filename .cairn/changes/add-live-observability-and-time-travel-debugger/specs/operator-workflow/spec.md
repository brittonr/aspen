## ADDED Requirements

### Requirement: Operators inspect live cluster state via scoped read-only CLI and registered aspen-tui and step ReplayComplete capsules
r[molten.operator_workflow.live_tui_and_time_travel_debugger] Aspen MUST provide read-only per-scope authenticated live inspection commands (`cluster top`, `dataspace watch <pattern>`, `actor inspect <id>` over `molten/observe/1`), an explicitly registered workspace `crates/aspen-tui` terminal dashboard (preserving unrelated local `.pi/` state), and an interactive `trace debug <capsule>` time-travel debugger stepping `ReplayComplete` capsules forward/backward through Preserves turns, Prolly state diffs, and `first_divergence` checks. Active observation streams MUST fence every queued frame release on the current grant generation so revoking a grant with observations already queued emits **zero subsequently authorized releases** and terminates fail-closed, and slow observers MUST be evicted cleanly without unbounded node buffering.

#### Scenario: Live dataspace watch, registered aspen-tui, and offline time-travel debugger work end-to-end
- GIVEN a live cluster running an actor and an authorized operator holding scoped read-only observe grants
- WHEN the operator runs `dataspace watch` and `aspen-tui` to observe live state and steps a `ReplayComplete` capsule in `trace debug` against a modified handler from an empty state root with network disabled
- THEN `dataspace watch` and `aspen-tui` render live assertions/retractions and cluster health read-only, and `trace debug` steps backward/forward and pinpoints the exact first diverging turn and field.

#### Scenario: Mid-stream grant revocation with queued observations emits zero subsequent releases, and unauthorized/slow watchers deny cleanly
- GIVEN an unauthorized caller, an active `dataspace watch` subscriber whose grant is revoked while observations are already buffered in the send queue, or a slow consumer exceeding its bounded send queue
- WHEN `molten/observe/1` evaluates the delivery-boundary grant fence and backpressure limits
- THEN unauthorized callers deny before subscribing, revoking the grant with queued observations releases zero subsequent frames and closes fail-closed, and slow consumers disconnect cleanly without growing node memory.
