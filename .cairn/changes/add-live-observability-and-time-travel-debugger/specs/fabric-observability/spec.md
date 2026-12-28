## ADDED Requirements

### Requirement: Runtime initializes live tracing and per-scope capability-gated Prometheus and OTLP sinks with cardinality bounds
r[molten.fabric_observability.live_telemetry_and_causal_propagation] Aspen binaries MUST initialize `tracing_subscriber` at the imperative boundary, MUST provide opt-in, explicitly unicast-bound Prometheus/OpenMetrics `/metrics` (gated by current `observe:metrics-scrape` capability grants, incorporating Iroh `Endpoint::metrics()`/`iroh-blobs`/`iroh-gossip` registries via `iroh-metrics` `Registry::encode_openmetrics_to_string()` inside the authenticated handler and NEVER binding an unauthenticated `MetricsServer`) and non-blocking async OTLP exporters enforcing pure `CardinalityBudget` label ceilings, MUST exclude all raw secret credentials/keys from every sink, and MUST propagate canonical `CausalParentRef` correlation IDs across `IrohPeerMesh` streams without stalling Raft or actor execution when collectors are unreachable.

#### Scenario: Authorized scrape and multi-node causal propagation succeed without blocking on collector outage
- GIVEN two live nodes configured with opt-in Prometheus `/metrics` and OTLP export executing a cross-node actor invocation
- WHEN an authorized caller with current `observe:metrics-scrape` scrapes `/metrics`, spans export across nodes, and the OTLP collector is subsequently stopped
- THEN `/metrics` serves live counters/histograms within cardinality ceilings, exported spans share the exact cross-node `CausalParentRef`, and collector outage increments bounded drop counters without stalling runtime turns.

#### Scenario: Unauthorized scrape, cardinality burst, or raw credential leakage is blocked safely
- GIVEN an unauthenticated or expired `/metrics` scrape request, a high-cardinality label burst exceeding `CardinalityBudget`, and authenticated operations carrying live Ed25519 keys and UCAN tokens
- WHEN telemetry admission, cardinality capping, and sink emission run
- THEN unauthorized scrapes deny fail-closed, excess labels fold into a bounded overflow counter without unbounded memory growth, and zero raw key or credential bytes appear in any sink.
