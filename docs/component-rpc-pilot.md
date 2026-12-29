# Component RPC pilot (Retired)

> **Status: Retired (Wasmtime 33 wRPC pilot removed).**
>
> The Wasmtime 33.0.0 wRPC hello-world pilot (`component-rpc` and `component-rpc-telemetry`
> Cargo features, `src/componentrpc/`, `src/cli/runtime/pilots/componentrpc.rs`,
> `tests/componentrpc.rs`, `config/component-rpc/`, and the `wasmtime-rpc`,
> `wasmtime-wasi-rpc`, `wrpc-runtime-wasmtime`, and `wrpc-transport` dependencies) has been
> retired and removed from the active Aspen workspace so the repository builds a single
> Wasmtime 49.0.5 + Cranelift stack.
>
> - **Fail-closed denial**: Requesting `--features component-rpc` fails explicitly in Cargo,
>   and selecting any retired Wasmtime 33 pilot profile identifier
>   (`molten.component-rpc.hello.v1`, `molten-wrpc-wasmtime33-unary-sync-v1`, or
>   `molten-wrpc-wasmtime33-otel-tracing-v1`) fails closed in
>   `molten_wasm_policy_core::component::retired::reject_rpc_profile` and
>   `molten_wasm_policy_core::component::profile::validate_runtime` with zero silent fallback.
> - **Preserved historical evidence**: Archived pilot records under
>   `.cairn/archive/2026-11-18-pilot-wrpc-component-transport/` remain untouched and scoped
>   strictly to their loopback fixtures.
> - **Transferred invariants for any successor Wasmtime 49 profile**: Any future versioned
>   component RPC profile on Wasmtime 49 MUST preserve Mantle materialization, dual
>   wire/Preserves identity retention, admitted fabric transport, full Basalt/UCAN authority,
>   explicitly declared call shapes, canonical replayable transcripts, diagnostic-only
>   redacted telemetry, a pure deterministic functional core, and explicit non-claims.
> - **Canonical profile identity note**: `wasm_component::r#ref` (`molten_wasm_policy_core::component::profile::r#ref`)
>   has been upgraded to compute domain-separated BLAKE3 over canonical packed Preserves
>   bytes (`molten.wasm-component-profile-ref.v2`) rather than Rust `Debug` text.

## Successor Wasmtime 49 profile: `molten-fabric-wit-rpc-v1`

The retired Wasmtime 33 pilot has been succeeded on Aspen's single Wasmtime 49 stack by the versioned `molten-fabric-wit-rpc-v1` typed WIT RPC profile, paired with the separately admitted no-WASI Fabric component world (`molten.wasm.component.fabric.v1`, [`wit/aspen-fabric/fabric.wit`](../wit/aspen-fabric/fabric.wit), [`config/wasm-component-runtime/fabric-profile.ncl`](../config/wasm-component-runtime/fabric-profile.ncl)) and the `#![no_std]` guest SDK ([`crates/aspen-sdk`](../crates/aspen-sdk/src/lib.rs), [`crates/aspen-sdk-macros`](../crates/aspen-sdk-macros/src/lib.rs), [`examples/aspen-actor-sdk/src/lib.rs`](../examples/aspen-actor-sdk/src/lib.rs) at 38 LOC):

- **Pure `#![no_std]` planning and transcript kernel (`crates/molten-wasm-policy-core/src/witrpc/`).** [`crates/molten-wasm-policy-core/src/witrpc/mod.rs`](../crates/molten-wasm-policy-core/src/witrpc/mod.rs) defines `PROFILE_ID = "molten-fabric-wit-rpc-v1"`, `ALPN = "molten/fabric-wit-rpc/1"`, stream discriminator `b"MWR1"`, canonical transcript schema `molten.fabric-wit-rpc-transcript.v1`, denial receipt schema `molten.fabric-wit-rpc-denial-receipt.v1`, and bounded redacted telemetry enforcement (`MAX_TELEMETRY_ATTRIBUTES = 16`, `MAX_TELEMETRY_VALUE_BYTES = 256`, denying `FORBIDDEN_TELEMETRY_KEYS` including `authorization`, `credential`, `password`, `raw_payload`, `secret`, `timestamp`, `token`, `trace_id`).
- **Unified `Local` / `Remote` `RpcClient` and Wasmtime 49 dispatcher (`src/wasm_component/witrpc/`).** [`src/wasm_component/witrpc/mod.rs`](../src/wasm_component/witrpc/mod.rs) and [`channel/mod.rs`](../src/wasm_component/witrpc/channel/mod.rs) expose a clean-room `irpc`-inspired unified `RpcClient` over `Local` (`LocalRpcServer`, carrying truthful `LocalInProcess` transport provenance rather than fabricating a QUIC session) and `Remote` (dedicated pooled QUIC connection negotiated with ALPN `molten/fabric-wit-rpc/1` keyed by `(EndpointId, Alpn, Generation)`, never multiplexed onto `molten/mesh-pool/2`). Remote streams carry the `b"MWR1"` byte-level discriminator, use zero `postcard` serialization, and forbid 0-RTT (authenticated 1-RTT handshake only).
- **Transferred safety and admission invariants.** Both `Local` and `Remote` invocations traverse the exact same `Router` admission, `WasmtimeHandler` callee execution ([`callee.rs`](../src/wasm_component/witrpc/callee.rs)), and transcript recorder: Mantle-materialized component binding (rejecting loose bytes), dual retention of WIT wire-value digests and canonical packed Preserves request/result refs (`measure_dual_identity`), full Basalt/UCAN authority binding caller and callee component refs, resource/delivery/retry-dedup checks, explicitly declared unary call shapes denying undeclared WIT streams/futures/implicit cancellation fail-closed, and deterministic replayable transcripts.
- **Verification suites.** Hegel admission and telemetry-redaction properties, live cross-node concurrent `iroh` QUIC invocations over dedicated ALPN `molten/fabric-wit-rpc/1`, and planted negative controls (cross-ALPN `molten/mesh-pool/2` denial, substituted callee ref, conflicting retry/dedup identity, altered resource/delivery transcripts, loose artifacts, undeclared call shapes, unadmitted methods, 0-RTT, Postcard, and revoked grants) live in [`src/wasm_component/witrpc/tests/dispatch.rs`](../src/wasm_component/witrpc/tests/dispatch.rs), [`src/wasm_component/witrpc/tests/hegelprops.rs`](../src/wasm_component/witrpc/tests/hegelprops.rs), and [`src/wasm_component/witrpc/tests/liveiroh.rs`](../src/wasm_component/witrpc/tests/liveiroh.rs).
- **Explicit non-claims.** Passing `molten-fabric-wit-rpc-v1` dispatch and transcripts do not claim `protocol-stability`, `semantic-equivalence`, `exactly-once-delivery`, `crash-recovery-proof`, `component-correctness`, `hardware-side-channel-immunity`, or `multihost-production-qualification`. See also [admitted Fabric component profile](wasm-component-runtime.md#admitted-fabric-component-profile-moltenwasmcomponentfabricv1).

## Historical scope and archived cohorts

The historical `component-rpc` pilot was opt-in. Defaults and existing dataspace,
node-control, job, service and local component protocols were unchanged. The only archived
RPC was `wrpc-examples:hello/handler.hello: func() -> string`.

The archived upstream was [wRPC v0.15.0](https://github.com/bytecodealliance/wrpc/tree/aa01409ed38bf7a978570ff567c4475376925df6):
`wrpc-runtime-wasmtime` 0.29.0, `wrpc-transport` 0.28.4 and isolated Wasmtime 33.0.0.
No `wrpc-runtime-wasmtime` release targeted Wasmtime 49, so the cohort has been retired
completely rather than kept alongside Wasmtime 49.0.5. The retired configuration directory
(`config/component-rpc/`) and runtime implementation (`src/componentrpc/`) are no longer
present in the active tree; the historical record below is retained for traceability.

Mantle owns guest compilation, bindings, WAC composition, WASI virtualization
and all production artifact bytes. Molten contains no guest-build command.
Mantle's `wrpc-reference-bundle` supplies:

- `manifest.json`, schema `mantle-wrpc-reference-bundle-v1`;
- standalone `client/materialization-bundle.json` and server equivalent;
- each role's `runtime-profile.json` and exact selected world WIT;
- the complete source/binding/composition/virtualization member closure;
- `capability/`, mirroring immutable logical member paths under an authorized
  root instead of requiring a filesystem `/` capability.

The standalone client exports `run() -> u32`, calls the imported remote hello,
checks `hello from Rust` and returns 42. The server exports the actual hello
function. WAC-composed artifacts are comparison-only, never remote evidence.
`Bundle::load_package` reuses the existing published Mantle structural/byte
verifier and private no-follow snapshots. Loose, missing, wrong-cohort and
comparison artifacts do not become an admitted bundle.

## Real invocation and evidence

The existing fabric frame API acknowledges delivery by echoing a frame. An
acknowledgement is **not** an RPC result. The pilot uses this explicit flow:

1. Check current policy, signed UCAN issuer/audience/grant, holder signature,
   replay backend, exact components/WIT, both peer identities, generation,
   resource contract, delivery policy, invocation and dedup context.
2. Persist a canonical intent through a held output directory capability.
3. Send the canonical request on an admitted fabric session.
4. Verify the inbound peer and request mapping; invoke the actual measured
   server using `wrpc_runtime_wasmtime::call` and its real value codec.
5. Carry the independently encoded result on the admitted reverse session.
6. Return it to the materialized client's import through upstream
   `wrpc_runtime_wasmtime::link_item` and `wrpc_transport::Invoke`.
7. Persist participant transcripts and terminal observations. Publish the
   aggregate report last.

The hello wire request is empty; the Preserves envelope is not. Results are a
minimal unsigned LEB32 string length plus exact UTF-8 bytes. Strict admission
rejects nonminimal lengths, overflow, truncation, trailing bytes and excessive
payloads. Wire digests and canonical Preserves envelope identities remain
separate. Mapping success is not a general equivalence proof.

Scopes bind caller/callee components, WIT pair, complete bundle, policy,
resources, caller/server Iroh identities, request and derived response
sessions, delivery, dedup, generation and logical deadline. The actual authority
module uses Basalt enforcement and UCAN token, holder-signature and replay
verification, not caller-provided booleans or a permissive authority trait.
Leases are non-clonable and each client session is consumed at most once.

Every new identity uses canonical packed Preserves through `crate::codec`.
The existing shared `wasm_component::r#ref` still hashes Debug-rendered profile
fields; this inherited provider compatibility contract was not changed. It
must not be advertised as a stronger new canonical-profile identity.

Failures after an attempted request are uncertainty requiring reconciliation,
not a new policy denial or an invitation to retry. Automatic retries are zero.
Journal intent/live/terminal files are create-new and synced. A missing
terminal file after a crash does not prove that nothing happened. This rail
makes no exactly-once or crash-recovery claim.

## Operator integration contract

The root command owner mounts `src/componentrpc/mod.rs` as `component_rpc` and
resolves explicit user-selected directory roots to held capabilities. Domain
code never discovers ambient roots or reconstructs paths after admission.

Feature-gated root commands and their exact domain calls:

| Command | Domain call |
| --- | --- |
| `component-rpc run-fixture --bundle-root B --staging-root S --output-root O` | `operator::run(&B, &S, &O).await` |
| `component-rpc show --output-root O` | `operator::show(&O)` |
| `component-rpc replay --bundle-root B --staging-root S --output-root O` | `Bundle::load_package(&B, &S)`, then `operator::replay(&O, &bundle)` |

The `component-rpc` feature selects the existing root dispatch; optional
telemetry additionally requires `component-rpc-telemetry`. Source wiring alone
does not establish that a binary or a bundle-backed call was executed.
Output roots must be fresh. Readback validates both canonical transcript refs
and their recorded values. Offline replay decodes persisted Preserves, checks
exact bundle/component/WIT scope, and consumes recorded effects without
opening listeners, consulting wall time or granting live authority.

`run-fixture` uses fixed test-only keys and verification time to exercise real
signed UCAN admission. It is not a production credential fallback. It runs
actual wrong-grant, wrong-peer, ungranted-component, invalid-holder-signature,
duplicate-nonce, current-policy-deny, missing-token, expired-authority,
resource-deny and delivery-contract-drift gates. A callee other than the
measured server fails bundle admission, and a caller that expects another
transport profile is denied by endpoint import admission before any dial.
Actual `Invoke` calls with wrong world/function and excessive arguments must
leave the valid session unused; the subsequent real call must still succeed,
and a second attempt after it is denied without new journal or transport
effects.
Package and transcript negative cases are evaluated against the actual
handoff/completed transcript, never fabricated successful evidence. The
focused tests in `tests/componentrpc.rs` cover exact mapping boundaries,
unsupported call shapes and bounded diagnostic fields.

## Optional actual OpenTelemetry-WASI export

`component-rpc-telemetry` additionally enables a separate Mantle emitter bundle;
it does not widen either hello guest's imports. The selected interface is
[WASI OTel revision e5262a8](https://github.com/WebAssembly/wasi-otel/tree/e5262a84044aff064c9599eebc05013bb3432795),
`wasi:otel/tracing@0.2.0-rc.2`. The real callbacks are `current-span-context`,
`on-start` and `on-end`; the tracing import's own record, flags, enum and
variant type exports are admitted beside exactly those three callbacks, and a
resource or any other exported item is denied. Type-only `wasi:otel/types` and
wall-clock datetime imports are admitted only with no effect functions/resources.
Actual clocks, network access and arbitrary telemetry interfaces remain denied.

Mantle's `wrpc-telemetry-reference-bundle` has schema
`mantle-wrpc-telemetry-reference-bundle-v1`, role `telemetry`, standalone
`run(mode: u32) -> u32`, and an unchanged capability mirror. Its exact emitter
uses safe mode 0, secret-attribute mode 1 and 33-span mode 2. A producer's WAC
comparison sink is not the trusted consumer host.

The exporter requires a separate current policy and signed UCAN ability
`component-rpc/diagnostics-export`, scoped to emitter, canonical receipt and
sink capability. RPC invocation authority cannot authorize telemetry export.
The real tracing callbacks enforce a single active span, trusted context,
32-span queue, fixed approved names, payload-minimized attributes, no events
or links and no application-acceptance status. Unknown attributes, including
`authorization`, are denied. Only a matching canonical receipt attribute is
allowed. Trace IDs, timestamps, credentials and raw application payloads never
enter exported records. Completed output is bounded to 64 KiB and written
create-new to `otel-diagnostic.preserves` through the separately admitted sink.
This is a WASI OTel diagnostic file exporter, **not an OTLP protocol claim**.

Root integration for `component-rpc telemetry-fixture` calls
`telemetry::operator::run_fixture(telemetry::operator::Input { package, staging,
rpc_output, sink, sink_ref }).await`. `telemetry-show` calls
`telemetry::operator::show(&sink)`. The fixture first proves RPC-only authority
is denied, then checks the actual mode-1 secret rejection and mode-2 queue
rejection before running safe mode. It checks no diagnostic file appeared for
those failed modes, reads back safe output and verifies that the existing RPC
report was unchanged. It publishes a diagnostic-only fixture summary, not a
new application acceptance receipt.

The independent `diagnostics` module is merely a bounded native projection;
it is not mislabeled as WASI OTel or OTLP. Export failures cannot mutate,
replace or grant authority from the canonical RPC receipt.

## Graduation, retirement and verification

Promotion requires exact-cohort real client/server conformance, complete
negative admission coverage, canonical replay, bounded uncertainty handling,
independently admitted telemetry behavior and a written overlap decision for
existing Iroh protocols. Any unsupported async dependency, policy regression,
required local guest build, unbounded exporter or unstable cohort keeps the
pilot experimental or retires it. Success proves neither protocol stability,
semantic equivalence, transport security, production readiness, component
correctness nor replacement eligibility.

The original delegated source handoff ran no builds or execution checks.
Root optional dependencies, module mounts and command dispatch are now present.
The published Mantle structural/source-closure verifier is already selected at
`dd2bebab894688d07e7a29c75c1437f4ecc120df`; that API is not a missing prerequisite.

Mantle's retained 2026-11-03 `wrpc-profile-resolution` observation records a
successful reference-pair build after selecting Octet's `wrpc-reference`
profile. This supersedes the earlier profile/materialization failure, not the
remaining real-byte producer acceptance or remote RPC execution obligations.
The independently admitted immutable package/bundle binding, actual request and
result, replay, negative authority/materialization cases and focused quality
gates remain required. The separate telemetry bundle cannot borrow the hello
pair's build result. Source files, a successful producer build or CLI help do
not qualify the pilot or authorize a locally rebuilt guest substitute.

The [2026-11-17 local control observation](../.cairn/archive/2026-11-18-pilot-wrpc-component-transport/evidence/local-controls-2026-11-17.json)
retains the clean source commit, selected feature/environment, input and image
BLAKE3 identities, passing local controls and actual CLI inspection. It
preserves the earlier pre-test temporary-filesystem failure separately. The
component-RPC integration maintainers own this repeatable local recipe; it is
not a producer, transport, telemetry-host or release acceptance record.

The [2026-11-18 real-bundle run](../.cairn/archive/2026-11-18-pilot-wrpc-component-transport/evidence/real-bundle-run-2026-11-18.json)
ran the hello call, offline replay and the telemetry fixture with Molten
`7e158a95c` against the bundles published by Mantle `c376f843e`, and binds the
source commit, binary image, producer revision, bundle identities and outputs.
It runs over the loopback fixture fabric. It is not remote or cross-host RPC,
transport-security, production-credential or release evidence.

The [2026-11-18 admission run](../.cairn/archive/2026-11-18-pilot-wrpc-component-transport/evidence/real-bundle-admission-run-2026-11-18.json)
repeated that run with Molten `43482e4b1`, which adds the ungranted- and
unmeasured-component, delivery-contract, transport-profile and second-attempt
denials; all 38 negative cases were rejected. It also compares each
`profile.ncl` value that a run can observe with what the run admitted. Nothing
checks that correspondence automatically, so it holds only for this run.

The [2026-11-18 verification record](../.cairn/archive/2026-11-18-pilot-wrpc-component-transport/evidence/verification-2026-11-18.md)
lists the focused tests, Clippy and Octet over `component-rpc-telemetry`, and
the Cairn gates. The configured Octet scope builds default features only, so
the feature-enabled check ran by hand: it first reported 56 distinct findings
(110 across the library and test targets). Molten `ed52b83c0` repairs 55 of
them and allows one with a stated reason. Nothing repeats that check
automatically.
