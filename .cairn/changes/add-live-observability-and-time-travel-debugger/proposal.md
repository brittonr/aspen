## Why

Aspen possesses deterministic replay, canonical `RuntimeTurnCause` causality, and Prolly state roots—yet operators remain blind at runtime and lack interactive tooling to exploit deterministic replay:

1. **Silent tracing & zero live telemetry endpoints**: `tracing_subscriber` is not in `Cargo.toml` and is never initialized in `molten`, silently dropping all `tracing::*` events. `crates/molten-runtime-shell/src/observability/` (pre-C2 `src/fabric_observability/`) only renders static snapshots with no live authenticated Prometheus `/metrics` server, no live OTLP exporter, and no cross-node causal trace propagation.
2. **One-shot startup eBPF read & empty TUI**: Linux eBPF host observation (`linux-ebpf-observability`) is restricted to a one-shot startup file read (`--linux-observation-selection`). `crates/aspen-tui/` has no `Cargo.toml` or source (only untracked `.pi/` state that must be preserved), and there is no live `cluster top`, `dataspace watch`, or `actor inspect`.
3. **Replay locked behind fixtures**: Deterministic replay and `first_divergence` comparison exist only as pure cores and hardcoded fixtures. Operators cannot capture a live actor/node execution window into a typed capsule (distinguishing redacted diagnostic bundles from replay-complete capsules) and interactively step backward/forward through Preserves turns and Prolly diffs.

## What Changes

- **Capability-Gated Live Telemetry, Bounded Cardinality & Cross-Node Causal Propagation**: Wire `tracing_subscriber` into `crates/molten-cli` / `molten node serve`; add opt-in, explicitly bound, **per-scope capability-gated** Prometheus/OpenMetrics `/metrics` (`observe:metrics-scrape`)—using the post-C2 reviewed **`iroh-metrics`** cohort (`>=1.0.2`, e.g., `1.0.3` resolved by `iroh 1.5.0`) `Registry::encode_openmetrics_to_string()` to collect `Endpoint::metrics()`, `iroh-blobs`, and `iroh-gossip` transport counters through Aspen's `CardinalityBudget` and auth gate while explicitly **never** enabling unauthenticated `iroh_metrics::service::MetricsServer`—and async non-blocking OTLP exporters with strict label/cardinality ceilings, currentness checks, and zero raw secret/credential leakage; propagate canonical `CausalParentRef` across `IrohPeerMesh` streams into `RuntimeTurnCause`.
- **Continuous Bounded Linux eBPF Host-Observation Ingestion**: Add a continuous bounded capability-rooted streaming eBPF host-observation port replacing the one-shot startup file read, handling collector loss, stream truncation, and restart cleanly without blocking node startup or fabricating host metrics.
- **Read-Only Live Introspection Streams & Registered `crates/aspen-tui`**: Expose the authenticated read-only `molten/observe/1` stream enforcing per-scope grants (`observe:cluster-top`, `observe:dataspace-watch`, `observe:actor-inspect`), mid-stream grant revocation checks, and slow-watcher bounded eviction. Implement `crates/aspen-tui` as an explicitly registered workspace crate (listed in `Cargo.toml` `[workspace] members`, Octet `default_scope`, `[profile.release.package]`, `moltenOwnedCrates`, `license-policy.tsv`, preserving unrelated local `.pi/` files) alongside CLI `cluster top`, `dataspace watch <pattern>`, and `actor inspect <id>`.
- **Strict Diagnostic vs Replay-Complete Capsule Capture & Interactive Time-Travel Debugger**: Add an opt-in fixed-capacity flight recorder (`trace capture`, gated by `observe:trace-capture`) that explicitly distinguishes two capsule classes:
  - `CapsuleKind::DiagnosticRedacted`: secret-redacted / bounded-watermark diagnostic traces suitable for inspection and support, which **refuse exact replay fail-closed** because missing/redacted bytes cannot be reconstructed.
  - `CapsuleKind::ReplayComplete`: explicitly authorized complete captures binding an exact reconstructible starting Prolly snapshot, complete artifact closure, and all permitted effect input/output bytes with zero evicted turns, enabling byte-identical offline stepping in `trace debug <capsule>` from an **empty state root with network disabled**.
- **Cross-Repo Rising-Tide Boundaries**: Align bounded sink/OTLP/cardinality primitives upstream in `bounded-observability` (`rad://z3fJUVhxmp9aktmv8Qax3Jf8psJ1h`) and continuous eBPF collector streaming in `onixcomputer/onix-modules` + `onixcomputer/onix-core`.

## Success Criteria

- **SC-01**: Live nodes emit structured `tracing_subscriber` logs, serve per-scope capability-gated `/metrics` (denying unauthorized scrapes and enforcing cardinality ceilings), export non-blocking OTLP spans with cross-node causal correlation refs, and leak zero raw credentials.
- **SC-02**: Continuous eBPF host-observation ingestion streams bounded host observations live and recovers cleanly across collector loss/restart without blocking serving or fabricating observations.
- **SC-03**: `cluster top`, `dataspace watch <pattern>`, `actor inspect <id>`, and registered `crates/aspen-tui` operate via read-only scoped grants, terminating active subscriptions immediately on mid-stream grant revocation and evicting slow watchers cleanly.
- **SC-04**: `trace capture` cleanly distinguishes `DiagnosticRedacted` vs `ReplayComplete` capsules; `trace debug <capsule>` replays a `ReplayComplete` capsule bit-identically from an empty state root with network disabled, pinpoints `first_divergence` against a patched/tampered handler, and refuses exact replay fail-closed whenever required inputs were redacted or evicted.

## Out of Scope

- Exposing unauthenticated `/metrics` or inspection listeners on wildcard interfaces (`0.0.0.0` / `::`) by default.
- Attempting exact offline replay from redacted or ring-buffer-evicted diagnostic capsules.
- Deleting unrelated local `.pi/` files inside `crates/aspen-tui/` or treating telemetry dashboards as lifecycle/release authority.

## Capabilities

### Added Capabilities
- `fabric-observability`: Live `tracing_subscriber` wiring, per-scope capability-gated `/metrics` and OTLP exporters with cardinality limits, and cross-node causal propagation.
- `linux-ebpf-observability`: Continuous bounded streaming eBPF host-observation ingestion with collector loss/restart handling.
- `runtime-spine`: Causal turn indexing (`RuntimeTurnCause` + actor incarnation + `CausalParentRef`) and distinct `DiagnosticRedacted` vs `ReplayComplete` live flight-recorder capsules.
- `operator-workflow`: Live read-only `cluster top`, `dataspace watch`, `actor inspect`, explicitly registered `crates/aspen-tui` dashboard, and interactive `trace debug` time-travel stepper.

## Impact

- **Files (Post-C2 Vertical Crate Paths)**:
  - `Cargo.toml` (`tracing-subscriber`, explicit `[workspace] members` entry for `crates/aspen-tui`), `flake.nix`, `license-policy.tsv`
  - `crates/molten-dataspace-core/src/turn/` (causal index fields binding actor incarnation + cross-node `CausalParentRef`)
  - `crates/molten-runtime-shell/src/observability/` (capability-gated Prometheus `/metrics`, non-blocking OTLP exporter, cardinality limiter, continuous eBPF stream adapter)
  - `crates/molten-runtime-shell/src/world/` (flight recorder emitting `DiagnosticRedacted` vs `ReplayComplete` capsules + `TimeTravelSession` stepper)
  - `crates/aspen-tui/` (new explicitly registered workspace crate; preserves local `.pi/`)
  - `crates/molten-cli/src/` (`cluster top`, `dataspace watch`, `actor inspect`, `trace capture`, `trace debug`)
  - `docs/fabric-observability.md`, `docs/world-replay-capsules.md`, `docs/linux-ebpf-observability.md`
- **Upstream Rising-Tide Repos (Exact Consumed Sources)**:
  - `bounded-observability` (`rad://z3fJUVhxmp9aktmv8Qax3Jf8psJ1h`: live bounded Prometheus/OTLP sink, cardinality cap, and redaction contracts)
  - `onixcomputer/onix-modules` & `onixcomputer/onix-core` (continuous bounded OnixOS eBPF host-observation collector module & fleet deployment)
- **Testing**: Pure-core causal-index, cardinality, redaction, and `DiagnosticRedacted`-vs-`ReplayComplete` tests + Hegel properties; live unauthorized `/metrics` scrape denial, mid-stream `dataspace watch` revocation, slow-watcher eviction, OTLP collector outage non-blocking drop test, continuous eBPF collector loss/restart test, empty-state-root network-disabled `ReplayComplete` `trace debug` + `first_divergence` test, fail-closed replay refusal on redacted/evicted capsules, headless `aspen-tui` render test, Octet zero-finding gate (covering `aspen-tui`), `checks.license-boundary`, `nix run .#cairn-validate-strict`, and `nix flake check`.
- **Non-Claims**: Telemetry dashboards, Prometheus metrics, OTLP spans, eBPF streams, and diagnostic capsules remain advisory observations only and never grant mutation authority or override canonical deny receipts.
