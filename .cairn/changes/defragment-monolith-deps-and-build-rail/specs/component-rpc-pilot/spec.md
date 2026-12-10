## MODIFIED Requirements

### Requirement: Component RPC is an explicit pilot profile
r[molten.component_rpc.profile] The Wasmtime 33 wRPC hello-world pilot (`component-rpc` / `component-rpc-telemetry` features, `src/componentrpc/`, `wasmtime = "=33.0.0"`, `wasmtime-wasi = "=33.0.0"`, `wrpc-*`) MUST be retired and removed from the active workspace dependency graph so Aspen builds a single Wasmtime 49 + Cranelift stack. Historical pilot evidence MUST remain preserved untouched, any request for the retired Wasmtime 33 profile or feature MUST fail closed with no silent fallback, and any successor component RPC capability MUST be introduced only under a new versioned Wasmtime 49 profile that explicitly carries forward Mantle materialization, dual wire/Preserves identity retention, admitted fabric transport, full Basalt/UCAN authority, replayable transcripts, diagnostic-only telemetry, pure functional core decisions, and explicit non-claims.

#### Scenario: Workspace contains only Wasmtime 49 and rejects the retired Wasmtime 33 pilot
- GIVEN `Cargo.toml`, `Cargo.lock`, and `nix/feature-matrix.nix` after retiring the Wasmtime 33 `component-rpc` pilot
- WHEN `checks.feature-matrix` and the single-Wasmtime lockfile guard run, and a caller attempts to build with `--features component-rpc` or resolve the retired Wasmtime 33 profile
- THEN `Cargo.lock` contains zero `wasmtime = 33.*` or `cranelift-* 0.120.*` packages
- AND requesting the retired feature or profile fails explicitly with zero silent fallback while historical archive evidence remains intact.

### Requirement: Pilot guests are Mantle-materialized
r[molten.component_rpc.materialization] After retirement of the Wasmtime 33 wRPC pilot, the Mantle-materialization invariant transfers verbatim to any successor versioned component RPC profile: client/server components, bindings, and composition outputs MUST be supplied through a versioned Mantle materialization bundle that Aspen remeasures and admits, and Aspen MUST NOT build production RPC guests via ad-hoc local cross-builds.

#### Scenario: Loose artifact is denied under any successor RPC profile
- GIVEN a loose component artifact lacking a verified Mantle materialization bundle
- WHEN component RPC artifact admission runs
- THEN Aspen denies fail-closed before instantiation or network effects.

### Requirement: Wire values and Preserves envelopes are both retained
r[molten.component_rpc.bridge] After retirement of the Wasmtime 33 wRPC pilot, any successor component RPC profile MUST retain both typed WIT wire identities and canonical packed Preserves request/result identities without claiming unverified semantic equivalence.

#### Scenario: Malformed or mismatched mapping fails closed
- GIVEN a component RPC invocation whose WIT interface/method or canonical Preserves mapping identity does not match the admitted profile
- WHEN bridge validation runs
- THEN Aspen denies without transmitting frames or publishing results.

### Requirement: Transport remains an admitted fabric mechanism
r[molten.component_rpc.transport] After retirement of the Wasmtime 33 wRPC pilot, any successor component RPC profile MUST run exclusively over an admitted fabric transport profile and ALPN without silently rerouting unrelated node, Raft, or dataspace protocols.

#### Scenario: Unadmitted transport profile is rejected
- GIVEN a component RPC call targeting an unregistered ALPN or unadmitted transport session
- WHEN transport admission runs
- THEN Aspen denies before sending bytes.

### Requirement: Remote calls require full authority admission
r[molten.component_rpc.authority] After retirement of the Wasmtime 33 wRPC pilot, any successor component RPC profile MUST bind peer/session admission, operation identity, **caller and callee component refs**, WIT world/function scope, policy, Basalt/UCAN authority, resources, delivery, **retry/dedup**, and replay context before transport effects.

#### Scenario: Connected peer lacking method grant or presenting substituted callee or retry context is denied
- GIVEN an authenticated peer connected over an admitted session lacking a current method grant, substituting a different callee component ref, or altering retry/dedup context
- WHEN call admission runs
- THEN Aspen denies fail-closed before sending bytes or instantiating the callee.

### Requirement: First pilot excludes WIT streams and futures
r[molten.component_rpc.async_scope] The retired Wasmtime 33 unary hello-world pilot scope is closed; any successor versioned component RPC profile MUST explicitly declare its supported call shapes and deny undeclared WIT streams, futures, or implicit cancellation fail-closed.

#### Scenario: Undeclared async call shape is rejected
- GIVEN a call requesting a WIT stream or future not declared in the selected RPC profile version
- WHEN profile validation runs
- THEN Aspen rejects it as unsupported before invocation.

### Requirement: Call transcripts are replayable evidence
r[molten.component_rpc.transcript] After retirement of the Wasmtime 33 wRPC pilot, any successor component RPC profile MUST emit canonical replayable transcripts binding invocation, caller/callee component and WIT identities, wire values, Preserves envelopes, authority/**resource**, transport-session, **delivery**, **retry/dedup**, and terminal result identities, and offline replay MUST consume recorded effects without live transport.

#### Scenario: Reordered, cross-call, altered-retry, or altered-resource/delivery transcript fails closed
- GIVEN transcript records with mismatched invocation identities, reordered terminal events, a different retry/dedup identity, or altered resource/delivery context
- WHEN transcript validation runs
- THEN validation denies fail-closed.

### Requirement: Component telemetry is diagnostic only
r[molten.component_rpc.telemetry] After retirement of the Wasmtime 33 wRPC pilot (and its `component-rpc-telemetry` feature), any optional telemetry attached to a successor component RPC profile MUST remain separately admitted, bounded, redacted, and diagnostic-only without replacing canonical receipts.

#### Scenario: Telemetry containing raw credentials is denied or redacted
- GIVEN a telemetry record carrying unredacted secret or credential bytes
- WHEN redaction enforcement runs
- THEN raw secret bytes are excluded and telemetry never overrides canonical denial receipts.

### Requirement: Pilot decisions have a functional core
r[molten.component_rpc.functional_core] After retirement of the Wasmtime 33 wRPC pilot, any successor component RPC profile MUST keep profile/bundle admission, mapping validation, authority/resource planning, transcript validation, and replay comparison in pure deterministic `#![no_std]` or side-effect-free core logic.

#### Scenario: Identical admission inputs yield identical pure decisions
- GIVEN identical profile, bundle, authority, resource, and request inputs
- WHEN pure RPC admission evaluates them
- THEN it produces byte-identical canonical decisions without OS, network, clock, or Wasmtime side effects.

### Requirement: Pilot non-claims and validation remain explicit
r[molten.component_rpc.nonclaims] Historical Wasmtime 33 pilot records remain scoped strictly to their archived loopback fixtures, and any successor component RPC profile MUST preserve explicit non-claims preventing local or loopback RPC passes from claiming general production readiness.

#### Scenario: Loopback RPC pass cannot claim production readiness
- GIVEN a loopback component RPC test pass offered as production release proof
- WHEN evidence validation runs
- THEN Aspen rejects the overclaim fail-closed.

### Requirement: Pilot includes positive and negative evidence
r[molten.component_rpc.validation] Retirement of the Wasmtime 33 pilot MUST include positive verification of single-Wasmtime-49 workspace closure and negative verification that enabling the retired feature or selecting the retired Wasmtime 33 profile fails closed; any successor versioned RPC profile MUST supply its own positive and negative Mantle-materialized evidence suite.

#### Scenario: Retirement negative control confirms removed feature fails explicitly
- GIVEN a fresh check invoking `cargo check --features component-rpc` and a unit test resolving the retired Wasmtime 33 profile ID
- WHEN executed against the retired tree
- THEN both fail explicitly with clear diagnostics and zero fallback.
