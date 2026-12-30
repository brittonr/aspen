# Fabric observability and integrity

Molten separates operational observations from evidence, authority, and service semantics. Pure bounded decisions live in `crates/molten-core/src/fabric_observability/`; canonical Preserves projection, exporter rendering, capability-rooted reads, tracing effects, and operator composition live in `src/fabric_observability/`.

## Canonical observations

The fabric defines profile, descriptor, sample, event, health input, readiness policy, health decision, integrity plan, scan observation, finding, adapter profile/status/outcome, and snapshot records. Every observation names its source, profile, claim scope, generation, observation and expiry ticks, resource ref, evidence refs, and non-claims. Exporter formatting is not canonical identity.

Metric aggregation uses integer values and deterministic series identities. Descriptors select sum, last, minimum, or maximum semantics; counters require sum. Labels are validated against a finite descriptor vocabulary, sorted canonically, and bounded by profile. Duplicate samples, descriptors, labels, and series fail closed.

## Confidentiality and cardinality

Labels classify their values. Credentials, secrets, private paths, raw tickets, payloads, and unbounded identifiers require a reviewed field-specific redaction rule; otherwise validation denies export. Public values with known secret, token, private-key, ticket, or absolute-path markers are rejected as misclassified. This is a defense-in-depth check, not a claim that arbitrary secret text can always be recognized.

Profiles bound descriptors, labels and label bytes, series, events and detail bytes, queue bytes, snapshots and frequency, scan items, findings, and diagnostics. Exceeding a bound produces a typed denial, backpressure, drop, partial, unavailable, or failure outcome rather than silent truncation or unbounded growth.

## Export adapters

Versioned fabric adapter classes cover tracing, Prometheus, OpenTelemetry, durable-state scans, content verification, runtime counters, and deterministic simulation. Extensions provide canonical observations; they do not receive exporter registries, tracing subscribers, files, Redb handles, Iroh handles, or simulator runtimes.

- The Prometheus shell emits bounded text exposition from validated public series.
- The OpenTelemetry shell emits a deterministic newline-delimited JSON envelope suitable for an admitted sink.
- The tracing shell emits the canonical observation ref, not raw event payload or labels.
- Deterministic simulation uses the same renderer and delivery decision core with a bounded recording sink.

The generic sink boundary reports completion, drops, and typed failure. Availability, queue pressure, timeout, frequency, cancellation, permission denial, unsupported capability, corrupt input, and adapter failure are terminal canonical outcomes. There is no hidden retry. This implementation does not claim a live OTLP network collector or Prometheus server; a deployment sink remains an explicit adapter effect.

## Read-only integrity

Integrity plans enumerate canonical target refs and finite item/finding/byte limits. The durable-state adapter reads only through `Scope` capability roots. It never serializes host paths into observations. The content adapter accepts a read-only bounded source interface with no mutation methods. Both produce the same scan observations and pure result evaluation.

Missing, corrupt, mismatched, unexpected, over-bound, permission-denied, unsupported, cancelled, unavailable, and partial observations become bounded findings. A complete pass requires the declared inventory to be exhausted. Findings carry recommendations only and always set mutation authority to false. Repair, quarantine, retention, recovery, or deletion requires a separate operation-specific authority and policy ref that explicitly targets the finding.

## Health, readiness, and operator views

Node and system-extension status project into the canonical health model. Readiness consumes supplied ticks, rejects stale or missing required sources, and preserves local-component, adapter, system-extension, cluster, operator, and release-production scopes. The decision requires a current admitted health input at or above the requested scope. References retained with a policy cannot widen that scope; a local health digest is not cluster or release evidence.

Operator snapshots are bounded canonical artifacts over current series and evidence refs. They can report pass, degraded, unavailable, or deny for the declared scope. They do not grant capabilities, authorize repair, prove service correctness, establish global cluster truth, or establish release eligibility.

## Causal turn provenance

[`crates/molten-dataspace-core/src/turn/provenance.rs`](../crates/molten-dataspace-core/src/turn/provenance.rs) binds optional causal-index provenance into `RuntimeTurnCause` and `TurnCommitted` canonical records without altering the canonical bytes of legacy unindexed turns:

- **`ActorIncarnation`** (`actor-incarnation-v1`): binds a validated incarnation identifier (`MAX_ACTOR_INCARNATION_BYTES = 128`) and monotonic `generation` executing a committed turn.
- **`CausalParentRef`** (`causal-parent-ref-v1`): compact 32-byte (`CAUSAL_PARENT_REF_BYTES = 32`) canonical cross-node causal parent reference that correlates cross-node actor turns and projects deterministically into W3C `traceparent` headers.

## Live telemetry cardinality, redaction, and export adapters

Pure bounded telemetry admission and scrubbing cores live under [`crates/molten-core/src/fabric_observability/`](../crates/molten-core/src/fabric_observability/mod.rs), while host adapters live under [`crates/molten-node-host/src/observability/`](../crates/molten-node-host/src/observability.rs):

- **`CardinalityBudget`** ([`limits.rs`](../crates/molten-core/src/fabric_observability/limits.rs)): enforces non-zero ceilings (`CardinalityBudgetConfig`: `max_series`, `max_labels_per_series`, `max_label_name_bytes`, `max_label_value_bytes`, `max_values_per_label_key`). Excess series or distinct label values fold into `OVERFLOW_LABEL_VALUE` (`__overflow__`) and `OVERFLOW_SERIES_METRIC` (`aspen_observability_cardinality_overflow_total`) via `CardinalityDecision::{Admitted, FoldedToOverflow}` instead of growing memory unboundedly.
- **`RedactionPolicy`** ([`scrubbing/mod.rs`](../crates/molten-core/src/fabric_observability/scrubbing/mod.rs)): `RedactionPolicy::strict_default()` scrubs and verifies zero leakage across credentials, private key material, UCAN tokens, secret prefixes, raw tickets, private paths, and custom patterns (`DEFAULT_REDACTION_MARKER = "[REDACTED]"`).
- **Capability-gated OpenMetrics `MetricsScrapeHandler`** ([`metrics_handler.rs`](../crates/molten-node-host/src/observability/metrics_handler/mod.rs)): enforces `observe:metrics-scrape` (`OBSERVE_METRICS_SCRAPE_SCOPE`), validates explicit unicast non-zero bind addresses (forbidding wildcard `0.0.0.0`/`::` and port `0`), runs `CardinalityBudget` + `RedactionPolicy` zero-leakage verification, enforces `MAX_PROMETHEUS_EXPOSITION_BYTES`, and renders OpenMetrics 1.0 (`application/openmetrics-text; version=1.0.0; charset=utf-8`).
- **`NonBlockingOtlpExporter`** ([`otlp.rs`](../crates/molten-node-host/src/observability/otlp.rs)): queues bounded scrubbed `OtlpSpanRecord` batches (`MAX_OTLP_QUEUE_CAPACITY = 4_096`) correlated via `OtlpSpanRecord::from_turn_cause` (`CausalParentRef` -> W3C `traceparent`), tracks explicit drops on queue saturation, and delivers through `OtlpSinkPort` (including `InMemoryOtlpSink` for deterministic inspection) without blocking actor turns when a collector is unreachable.
- **Continuous Linux host observation stream:** [`LinuxHostObservationStream`](../crates/molten-node-host/src/observability/ebpf_stream/mod.rs) ingests bounded eBPF collector windows alongside startup reads with explicit `Unavailable` / `Reconnecting` transitions and gap watermarks; see [Linux eBPF observation boundary](linux-ebpf-observability.md#continuous-bounded-host-observation-stream).

## Authenticated live observation streams and read-only TUI

- **`ObserveStreamHub` (`molten/observe/1`)** ([`observe_stream.rs`](../crates/molten-node-host/src/observability/observe_stream/mod.rs)): serves authenticated read-only live subscriptions over ALPN `molten/observe/1` across `ObserveStreamKind::{ClusterTop, DataspaceWatch, ActorInspect}` gated by scopes `observe:cluster-top`, `observe:dataspace-watch`, and `observe:actor-inspect`. Bounded per-watcher queues (`MAX_WATCHER_QUEUE_FRAMES = 512`) evict slow watchers rather than applying backpressure to actors. Every queued frame release re-verifies grant currentness and revocation through `ObserveGrantFence` immediately before dequeue/send so revoking a grant emits zero subsequently authorized frames and terminates the stream fail-closed.
- **Read-only diagnostic TUI (`crates/aspen-tui`)** ([`crates/aspen-tui/src/lib.rs`](../crates/aspen-tui/src/lib.rs)): provides `TuiApp` with `ClusterTopView` (`cluster top`), `DataspaceWatchView` (`dataspace watch`), `ActorInspectView` (`actor inspect`), and `TraceDebugView` (`trace debug`), displaying `READ_ONLY_DIAGNOSTIC_BANNER` (`READ-ONLY DIAGNOSTIC VIEW (NO MUTATION AUTHORITY)`). All views are strictly read-only diagnostics and never override canonical deny receipts or exercise mutation authority.
- **Flight-recorder capsules and offline time-travel debugging:** [`FlightRecorder`](../crates/molten-node-host/src/observability/flight_recorder/mod.rs), `CapsuleKind::{DiagnosticRedacted, ReplayComplete}`, [`TimeTravelSession`](../crates/molten-core/src/fabric_observability/stepper/mod.rs), and `molten trace capture` / `molten trace debug` ([`trace.rs`](../crates/molten-cli/src/cli/ops/trace.rs)) are detailed in [world replay capsules](world-replay-capsules.md#live-flight-recorder-capsules-and-offline-time-travel-debugging).
- **Property and live verification suites:** Hegel properties for causal turn indexing, `CardinalityBudget` overflow capping, `RedactionPolicy` zero-credential leakage, redacted/evicted exact-replay refusal, and `TimeTravelSession` determinism live in [`src/fabric_observability/tests/hegeltelemetry.rs`](../src/fabric_observability/tests/hegeltelemetry.rs) and [`src/fabric_observability/tests/hegelreplay.rs`](../src/fabric_observability/tests/hegelreplay.rs). Live positive and planted negative integration tests covering authenticated loopback HTTP `/metrics`, non-blocking OTLP outage drop accounting, continuous eBPF stream recovery, `ObserveStreamHub` revocation with queued frames, slow-watcher eviction, scope separation, and empty-root offline replay live in [`src/fabric_observability/tests/livemetrics.rs`](../src/fabric_observability/tests/livemetrics.rs), [`src/fabric_observability/tests/liveebpf.rs`](../src/fabric_observability/tests/liveebpf.rs), [`src/fabric_observability/tests/liveobserve.rs`](../src/fabric_observability/tests/liveobserve.rs), and [`crates/aspen-tui/tests/headlessrender.rs`](../crates/aspen-tui/tests/headlessrender.rs).
