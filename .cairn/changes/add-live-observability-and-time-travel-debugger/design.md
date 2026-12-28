## Context

With C2–C5 establishing vertical shell crates, pooled Iroh transport, the event-driven node daemon, `aspen-sdk`, and the 10-noun read-only CLI, Aspen's remaining observability gap is turning its deterministic replay and structured observability models into live, capability-gated operator tooling without weakening authority or misrepresenting redacted data as replay-complete.

## Decisions

### Decision 1: Per-Scope Capability-Gated Telemetry Sinks with Cardinality Limits & Non-Blocking Export

**Choice:** Initialize `tracing_subscriber` at the imperative CLI/daemon boundary (`crates/molten-cli`, `crates/molten-runtime-shell/src/node/`). Add opt-in, explicitly unicast-bound (never wildcard default) Prometheus/OpenMetrics `/metrics` and async OTLP exporters under `crates/molten-runtime-shell/src/observability/` enforcing:
1. **Per-scope capability grants & currentness checks**: Scraping `/metrics` requires a valid current `observe:metrics-scrape` UCAN/auth token; OTLP export requires an explicit admitted sink configuration and scope; high-cardinality label sets are capped by a pure `CardinalityBudget` returning an explicit bounded overflow counter rather than growing memory unboundedly. Collect native Iroh transport, `iroh-blobs`, and `iroh-gossip` counters via the reviewed post-C2 **`iroh-metrics`** cohort (`>=1.0.2`, e.g., `1.0.3` resolved with `iroh 1.5.0`) using `Registry::encode_openmetrics_to_string()` ONLY inside Aspen's capability-gated `/metrics` handler after `CardinalityBudget` enforcement; explicitly **never** spawn or expose unauthenticated `iroh_metrics::service::MetricsServer`.
2. **Non-blocking fault isolation**: OTLP export uses a fixed-capacity ring buffer with drop-oldest counters so an unreachable collector never stalls Raft, dataspace, or actor turns.
3. **Cross-node causal correlation**: Propagate a compact 32-byte canonical `CausalParentRef` in `IrohPeerMesh` headers and bind it with actor incarnation into `RuntimeTurnCause` (`crates/molten-dataspace-core/src/turn/`), mapping to W3C `traceparent` at the OTLP edge while excluding raw secret credentials/keys.

**Rationale:** Ensures every telemetry sink obeys Aspen's explicit-authority, bounded-resource, and non-disclosure laws.

### Decision 2: Continuous Bounded Linux eBPF Host-Observation Stream

**Choice:** Add a continuous streaming port (`LinuxHostObservationStream`) alongside the existing startup read in `crates/molten-runtime-shell/src/observability/` consuming bounded, capability-rooted host-observation frames from the OnixOS collector (`onixcomputer/onix-modules`). Collector disconnect, stream truncation, or collector restart transitions the stream state explicitly to `Unavailable` / `Reconnecting` with gap watermarks without blocking node serving, crashing the daemon, or fabricating zeroed host metrics.

**Rationale:** Replaces static startup-only snapshots with live host-level visibility while preserving truthful unavailability semantics.

### Decision 3: Read-Only `molten/observe/1` Streams with Delivery-Boundary Grant Fencing & Registered `crates/aspen-tui`

**Choice:** Register C6's `molten/observe/1` protocol handler onto C3's shared `iroh::protocol::Router` when C6 lands to serve live `cluster top` (`observe:cluster-top`), `dataspace watch <pattern>` (`observe:dataspace-watch`), and `actor inspect <id>` (`observe:actor-inspect`). Fence **every queued frame release** on `molten/observe/1` and **every capsule seal** on the current grant generation (atomically verifying grant currentness and revocation immediately before dequeuing/sending each buffered frame and before finalizing any capsule seal—never relying on periodic polling intervals). Revoking a grant while observations are already buffered in the send queue MUST immediately terminate the stream with **zero subsequently authorized frame releases**. Cap per-watcher send queues and evict slow consumers cleanly. Implement `crates/aspen-tui` as an explicitly listed workspace member in `Cargo.toml`, `[workspace.metadata.octet] default_scope`, `[profile.release.package]`, `flake.nix` `moltenOwnedCrates`, and `license-policy.tsv`, preserving any existing local `.pi/` files untouched.

### Decision 4: Strict Separation of `DiagnosticRedacted` vs `ReplayComplete` Capsules & Offline `TimeTravelSession`

**Choice:** Split live flight-recorder captures (`trace capture`, requiring `observe:trace-capture`) into two distinct, non-interchangeable canonical capsule kinds in `crates/molten-runtime-shell/src/world/`:
- **`CapsuleKind::DiagnosticRedacted`**: Applies mandatory `RedactionPolicy` scrubbing sensitive effect inputs and permits bounded ring-buffer eviction watermarks. Useful for human inspection and support triage; **`TimeTravelSession` refuses exact deterministic replay fail-closed** on `DiagnosticRedacted` capsules because redacted or evicted bytes cannot reconstruct exact guest execution.
- **`CapsuleKind::ReplayComplete`**: Requires explicit `observe:trace-capture-replay-complete` scope, zero evicted turns since the captured starting Prolly snapshot root, complete artifact/schema/policy closure, and complete permitted effect input/output bytes (denying capture fail-closed if any required input is marked non-exportable/secret). `trace debug <capsule>` loads a `ReplayComplete` capsule from an **empty state root with network disabled**, supporting `next`, `prev`, `jump <turn>`, `inspect-state`, `diff`, and `replay-against <component>` highlighting exact `first_divergence`.

**Rationale:** Eliminates the logical contradiction between redacting effect inputs and promising byte-identical replay—making exact replay honest, verifiable, and safe.

## Cross-Repo Rising-Tide Boundaries

- **`bounded-observability`** (`rad://z3fJUVhxmp9aktmv8Qax3Jf8psJ1h`): Spawn a dedicated worker (narrow Kiln claim) to align live bounded Prometheus/OTLP sink traits, cardinality ceilings, and redaction filters upstream rather than duplicating bounded observability logic in Aspen.
- **`onixcomputer/onix-modules` & `onixcomputer/onix-core`**: Put the reusable continuous bounded eBPF collector module in `onixcomputer/onix-modules` and fleet host wiring in `onixcomputer/onix-core`.

## Risks and Mitigations

- **Redacted or truncated capsule mistakenly fed into exact replay**: *Mitigation*: Separate `CapsuleKind::DiagnosticRedacted` vs `CapsuleKind::ReplayComplete` types with explicit header/digest checks; `TimeTravelSession::replay_exact` rejects `DiagnosticRedacted` or watermarked-eviction capsules fail-closed.
- **Metrics cardinality explosion from unbounded actor keys or peer IDs**: *Mitigation*: Enforce bounded `CardinalityBudget` in pure core before rendering `/metrics` or emitting OTLP attributes, bucketing overflow into an explicit overflow series.
- **Unregistered `crates/aspen-tui` skipped by nextest/Octet/license gates**: *Mitigation*: Explicitly enroll `crates/aspen-tui` in `[workspace] members`, Octet `default_scope`, `[profile.release.package]`, `moltenOwnedCrates`, and `license-policy.tsv`.

## Testing and Verification Strategy

- **Pure-core**: Causal-index parent/incarnation binding, `CardinalityBudget` overflow capping, `RedactionPolicy` zero-credential-leakage tests, `DiagnosticRedacted` exact-replay refusal, and `TimeTravelSession` `#[hegel::test]` step/backstep/first-divergence determinism.
- **Live Integration & Negative Controls**:
  - Prometheus `/metrics`: authorized scrape passes; unauthorized/expired-token scrape denied fail-closed; high-cardinality label burst capped cleanly;
  - OTLP & causal propagation: cross-node `node A → actor B → dataspace C` shared correlation ref + collector-outage non-blocking drop counter + zero raw key/UCAN bytes in any sink;
  - Continuous eBPF stream: live bounded ingestion + collector kill/truncation/restart recovery without blocking node serving or fabricating metrics;
  - Live `molten/observe/1`: `dataspace watch` streaming + **mid-stream grant revocation terminating active stream immediately** + slow-watcher bounded eviction + unauthorized `cluster top` / `actor inspect` / `trace capture` denial;
  - `ReplayComplete` `trace capture` → `trace debug` executed from an **empty state root with network disabled** (proving exact reproduction + injected-handler `first_divergence`), plus fail-closed replay denial on `DiagnosticRedacted` and evicted-watermark capsules;
  - Headless `aspen-tui` snapshot render test over read-only stream.
- **Static & Policy Gates**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `checks.nextest`, workspace & library Octet zero-finding gates (covering `aspen-tui`), `checks.license-boundary`, `nix run .#cairn-validate-strict`, and `nix flake check`.

## Claim and Non-Claim Boundaries

- **Claims**: Capability-gated live tracing/Prometheus/OTLP with cardinality bounds, continuous bounded eBPF ingestion with loss/restart recovery, read-only live CLI/TUI introspection with mid-stream revocation, and honest `DiagnosticRedacted` vs `ReplayComplete` live-to-offline time-travel debugging.
- **Non-Claims**: Telemetry and debugger views remain diagnostic; they never override canonical deny receipts or grant mutation authority.
