# Aspen Architecture

<a id="molten-architecture"></a>

Aspen is a workload-neutral, policy-gated distributed-systems fabric built around a canonical, evidence-bearing envelope spine. The core design rules are simple:

> Effects happen only through admitted adapters; all communication and evidence has a canonical Preserves boundary.

> Deterministic playback is a central law: the same artifacts, dependency closure, initial state, schema refs, policy refs, handler profile, and deterministic seed or recorded effect log must produce the same canonical traces, receipts, outputs, and final state hash.

The detailed primitive, adapter, system-extension, workload, port-registry, reference-system, evidence-granularity, clean-room licensing, and no-OpenRaft rules are defined in [`distributed-system-fabric.md`](distributed-system-fabric.md).

## Fabric ownership

Pure primitives own deterministic validation, transitions, plans, bounds, and canonical identity inputs. The internal `molten-node-host` crate owns capability-rooted node state and typed local-store effects while excluding CLI, release policy, and workload semantics. Adapters perform capability-rooted filesystem, storage, transport, time, entropy, process, or telemetry effects without defining authority or workload semantics. Optional system extensions own long-lived distributed-service protocols and policies behind exact manifest and fabric-port admission. Applications consume admitted services without inheriting adapter or system-extension authority.

Canonical values are Preserves records identified with BLAKE3. Rust structure layout, debug text, backend handles, transport identity, clocks, randomness, and ambient process state are never canonical authority. Port resolution rejects unknown, duplicate, disabled, incompatible, over-authorizing, or silently substituted implementations.

The bounded execution port keeps executable policy in the pure core and process mechanics in one adapter. Canonical requests contain capability and content references, not host paths. The live adapter uses the exact pinned Bounded Exec cohort, while simulation uses the same request and receipt algebra. See [`fabric-execution.md`](fabric-execution.md).

The optional [compute-capacity service](compute-capacity.md) separates qualified accelerator offers and physical backing-pool reservations from membership's CPU/memory/storage descriptors and agent workers. Its pure transitions decide eligibility and charge overlapping views; a capability-rooted Redb owner atomically persists intent before backend activation and requires affirmative release evidence before uncharging. The supplied-observation adapter performs no hardware probes. Node-local exclusion and synthetic restart fixtures do not establish distributed allocation authority, live device fencing, grouping qualification or inference throughput.

No global coordination mechanism is mandatory. OpenRaft is not selected, adapted, or used. A consistency service is an explicit optional extension, and local verified transition laws do not imply whole-system correctness.

The optional [ChaosControl offline consumer](chaoscontrol-bounded-client.md#offline-instrumentation-consumer)
keeps versioned committed-apply encoding, independent expected-operation/state
checks and external-data admission pure. Its CLI reads bounded no-follow source
members and persists canonical receipts through the existing capability ledger;
status revalidates retained policy and bundle bytes before readback. Only
instrumentation data is admitted. Data coherence, distinct source IDs and
semantic comparison do not attest guest execution, physical faults, authority,
saved-snapshot replay or release readiness.

The [standalone batch pilot](standalone-batch-orchestration.md) under
`pilots/orchestration` is a separate workspace with its own explicit
operator policy and Redb databases. Its controller/worker application ports compose
Iroh, import-free Wasmtime and explicitly installed `pure-net-eval/v1` adapters,
but are not installed in the admitted Aspen runtime. Adoption changes no dispatcher, fabric-port or ALPN
registries, system-tier manifests, root workspace membership, or Basalt/Cairn
authority. Native integration requires the separate per-port gates in the pilot's
integration plan; successful same-host DAG execution grants no system authority.

The pure-net workload reuses the same accepted-attempt, capacity, cancellation,
stopped-retry and output-copy owners. Its manifest separately binds the real
executable/compiled closure, exact Noble producer and consumer overlay, canonical
program/input/IR/net, rules/arithmetic, limits and native grants. One retained
sequential arena resumes across bounded local handoffs; current authority is
rechecked before successful publication. Trusted native calculation is not a
sandbox, and same-host process-restart evidence neither overturns the producer's
performance NO-GO nor admits parallel reduction, portable checkpoints or a root
system extension.

The standalone pilot's RPC v3 preserves controller-side selected-run status
filtering and adds the typed component/pure-net carrier. Every peer upgrades
together without v1/v2 fallback. Content, policy, job, execution and durable-state
schemas advance to v2; old v1 snapshots fail closed rather than opening a second
ledger. Run/assignment and progress/cursor identities remain unchanged. These
standalone profiles do not alter the admitted Aspen fabric's ALPN registry.

## Executable system-extension tier

Long-running protocol and distributed-service implementations run through the separate system-extension host described in [`system-extension-runtime.md`](system-extension-runtime.md). A canonical manifest binds implementation identity, lifecycle callbacks, exact fabric-port versions, capabilities, policy/provenance evidence, finite resources, execution profile, state schema, compatible migrations, evidence profile, and non-claims. System-tier admission is required in addition to artifact availability; ordinary plugin metadata, service names, transport identity, and receipts cannot substitute for it.

The pure core plans generation-fenced lifecycle transitions, callback admission, deadlines/cancellation, overload behavior, typed effects, restart/quarantine, and state migration. The shell invokes admitted native or sandboxed code, validates its output before releasing typed port requests, accounts resources, and emits canonical lifecycle/callback/status evidence. Upgrade and rollback create new generations so delayed work from an old implementation cannot mutate current state. Native execution is trusted and is not a sandbox; the no-WASI Wasmtime fixture proves bounded callback invocation only, not production isolation or semantic correctness.

The public `node service-host` boundary loads bounded canonical native admission bundles through `node_service_host`, validates the opaque startup source gate before effects, verifies a current holder-signed UCAN/Basalt load request against independently provisioned operator trust, and reconstructs durable native supervisors before host orchestration. Measured executable/workspace handles stay alive across callbacks. Exact operation authority remains separate from source/bundle admission; public status does not project credential or payload material. See [public service-host admission](system-extension-runtime.md#public-node-service-host-admission).

Installed native collaboration effects use the separately governed [admitted native effect runtime](native-effect-runtime.md): explicit exact service/port/group/generation/policy/resource configuration, independent current install/route grants, a retained real scope replica/application, native intent recording, actual committed-state observation and materialized completion callbacks. Queue acceptance and callback success are not commits. Missing configuration and any post-effect uncertainty remain fail-closed/unresolved without implicit retries; definite pre-effect scope authority failures surface as canonical scope denial classes rather than opaque uncertainty. Source trust never grants effect authority.

The public keyed-counter composition connects the existing addressable-actor,
native-host, membership-persistence and coordination-delivery owners. Delivery
stays running while the actor checkpoints and drains; wake uses the existing
loss/recover transition with a fresh incarnation. Callback or queue success
alone is not semantic completion. The existing actor `Local` retains the original
successful canonical completion receipt and exact acknowledgement request;
readback requires that evidence as well as the native durable proof and exact
terminal delivery. Later independent acknowledgements cannot repair an original
refusal. Known pending native completion projects unknown without another effect;
corrupt or failed evidence reads remain errors. Required proof references are
order-independent without relaxing original-request identity. FIFO request
preview leaves older ready work unclaimed under a newer request's authority;
an exact retained ready payload resumes without another enqueue. Preparation
failures before any mutating owner call remain definite, while failures after
an attempted call preserve uncertainty. See
[addressable actors](addressable-actor-runtime.md) for the exact command, admission
and survival boundary.

The native lifecycle treats Drained as nonterminal: a fenced observed process
loss follows the existing failure policy before checkpoint recovery. Direct
recovery from Drained still denies; fresh-incarnation publication precedes
callback intent and ingress reopening.

Recovery-group supervision is admitted per system extension: an ordered member set with restart classes, an elapsed-time window and source ref, backoff, and member/group budgets. The pure planner returns an ordered stop/restart/quarantine/escalate plan over supplied bounded history. Permanent members restart within budget, transient members stop on success and restart only abnormal retryable exits, and temporary members stop on success. Supplied history keeps windowed budgets across supervisor replacement; planning is advisory and does not prove restart success.

The optional [content-replication extension](content-replication.md) derives current availability from admitted inventory and retains per-content deficits independently of executable actions. Historical transfer success cannot hide same-epoch loss: a fresh bounded repair needs fresh verification, while exact-operation replay retains only its original outcome. Cleanup preserves replica and fault-domain minima in the cumulative remainder; the shell separately admits deletion and cannot publish completion for unresolved demand or cleanup.

## Component execution adoption

Aspen retains component profile/WIT, canonical Preserves, materialization,
authority, actor/extension lifecycle, effects, replay and receipt meaning.
The pinned hardened Wasmtime v4 mechanism is the only component execution
backend. Its explicit instantiation checkpoint and independent memory ceilings
correct the exercised scheduling/allocation counterexamples without changing the
admitted product profile or WIT. The local product-owned Wasmtime path was
removed in one coupled cutover; rollback reverts that change as a unit. See the
[adoption status](wasm-component-runtime.md#shared-runtime-adoption-status) for
ownership, the archived paired-parity baseline, the approved operated-deadline
delta, rollback and non-claims. Producer publication and passing parity do not
establish component correctness or release eligibility.

The [SpaceWasm core pilot](spacewasm-core-pilot.md) is separate from Component
Model selection. Its engine retains in-memory continuations, rechecks admission
on resume and cancellation, and accepts only nondecreasing logical turns within
the original retention window. It does not export portable continuation state.

The non-test roots are `wasm_component::consumer::Actor` and
`system_extension::component::Executor`. Installation binds a verified Mantle
snapshot, a separate current admission envelope, exact artifact/import facts and
current grants; neither root accepts loose component bytes as an installation.
Their engine owns its epoch service, while Aspen retains authority, effect
publication, recorded replay and callback lifecycle decisions. Epoch interruption
does not interrupt a blocked synchronous host call. Source admission and execution
are separate facts. The [operated immutable consumer record](../.cairn/archive/1970-01-01-adopt-shared-wasm-component-runtime/evidence/2026-10-28-hosted-consumers/2026-10-29-operated-consumers.json)
retains matching genuine bundles, actor deadline/effect/replay denials and the full
installed-extension checkpoint/restart lifecycle through the published verifier.
These bounded observations do not prove correctness or release eligibility.

The separate `molten.wasm.component.effects.v1` candidate defines the versioned
`molten:component-effects@1.0.0` / `actor-effects` world but keeps
`execution_admitted=false`. Its closed linker declares only `effect-request`
and `invoke`, with no WASI; its sole operation is `blob.get` / `get` under
`hostcall:blob-get`. Canonical `component-effect-request-v1` carriers bind
generation, incarnation, sequence, import-grant references, the existing nested
`effect-request-v1`, and materialized `<blob-get OBJECT-CONTENT-REF>` input.
Canonical `component-effect-response-v1` carriers bind the full request-carrier
identity separately from the nested effect response's request identity and
carry exactly `<some OUTPUT>` or `<none>`. A pass requires output matching its
canonical reference; denial has neither. Both directions are bounded to 65,536
bytes, depth 32 (root zero) and 4,096 values/nodes for encoding and decoding;
annotations, embedded values, trailing bytes and noncanonical input are denied.

Aspen's runtime maintainers own this contract and its repeatable export/readback,
WIT-hash and negative-fixture rail. The immediate outcome is a durable wire and
operation definition, not execution activation. Decoding never grants authority:
a production host must freshly recheck exact policy/Basalt-UCAN/resource/recorded
references, lifecycle fences, monotone sequence, admitted artifact/handler/operation
and capability references before using existing effect ports. Replay binds full
carrier identities and run/handler/turn/boundary/sequence without live fallback.
WIT errors remain carrier/host failures, not invented policy or effect results.
The inactive `wasm_component::host` adapter implements this admission boundary
through the existing native callback value port. Host-owned current inputs carry
the actual installed manifest/profile, finite limits and Basalt/UCAN services;
the guest cannot grant itself authority by naming them. Its capability-ledger
value adapter performs bounded no-follow reads and independently measures bytes.
Request/intent publication precedes the blob read; response/completion publication
precedes success. Post-reservation host failures poison the session rather than
becoming policy denials or automatic retries. Publication is process-visible,
not a durable multi-file transaction. Exact offline replay has no live effect
port or authority-grant input and stops at its first divergence.
No production cutover or durable nonce store is claimed. The explicit candidate
roots still require operated evidence through a published effect-world verifier.
Shapes and ownership are specified in the
[candidate contract](wasm-component-runtime.md#contract-only-effect-request-world)
and [inactive host boundary](wasm-component-runtime.md#inactive-effect-host-adapter).

Separately from both the import-free `molten.wasm.component.v1` default and the
contract-only `molten.wasm.component.effects.v1` (`execution_admitted=false`)
candidate, Aspen admits the closed no-WASI `molten.wasm.component.fabric.v1`
profile over [`wit/aspen-fabric/fabric.wit`](../wit/aspen-fabric/fabric.wit)
(`aspen:fabric@1.0.0`, world `fabric-component`) authored in
[`config/wasm-component-runtime/fabric-profile.ncl`](../config/wasm-component-runtime/fabric-profile.ncl).
Its pure `#![no_std]` policy kernel lives in
`crates/molten-wasm-policy-core/src/fabric/`, its Wasmtime 49 hostcall adapter
and zero-adapter offline replay runtime live in
[`src/wasm_component/fabric/`](../src/wasm_component/fabric/mod.rs), its unified
`Local`/`Remote` Wasmtime 49 typed WIT RPC dispatcher (`molten-fabric-wit-rpc-v1`,
ALPN `molten/fabric-wit-rpc/1`) lives in
[`src/wasm_component/witrpc/`](../src/wasm_component/witrpc/mod.rs), and its
official `#![no_std]` guest SDK and reference actor live in
[`crates/aspen-sdk`](../crates/aspen-sdk/src/lib.rs),
[`crates/aspen-sdk-macros`](../crates/aspen-sdk-macros/src/lib.rs), and
[`examples/aspen-actor-sdk/`](../examples/aspen-actor-sdk/src/lib.rs) (38 LOC).
See [admitted Fabric component profile](wasm-component-runtime.md#admitted-fabric-component-profile-moltenwasmcomponentfabricv1)
and [Wasmtime 49 typed WIT RPC](component-rpc-pilot.md#successor-wasmtime-49-profile-molten-fabric-wit-rpc-v1).

Published Mantle intake delegates bounded directory source-closure identity and
copying to Mantle; every other role remains an independently measured regular
file. Opened source and staging capabilities bridge to the published verifier,
which must agree with every private-snapshot observation at Structural+Bytes.
The producer's tree framing, bundle identity, and empty directories are retained;
this is not an atomic snapshot of a concurrently mutable source. The separate
Aspen admission envelope remains required.
It grants no actor/extension installation or effect authority. See the
[component runtime boundary and adoption status](wasm-component-runtime.md#shared-runtime-adoption-status).

## Fabric time, scheduling, and entropy

The admitted runtime described in [`fabric-time-scheduler-runtime.md`](fabric-time-scheduler-runtime.md) keeps wall-clock observations, monotonic instants, logical event positions, and virtual instants as distinct canonical domains. Checked arithmetic and explicit evidence-bound conversion prevent silent crossing. Generation-fenced one-shot/periodic timers, a bounded runnable scheduler, purpose/capability-bound entropy streams, uncertainty-aware deadlines, finite retry plans, and local/fenced lease decisions share pure transition cores in `molten-core`.

Live clock/sleep and Unix cryptographic entropy are adapter effects; deterministic virtual time and seeded entropy are simulation adapters behind the same observable contracts. Exact clock, timer, scheduler, and entropy fabric ports deny unknown profiles and silent fallback. System extensions consume them through active-generation and manifest-resource snapshots. Event receipts omit entropy output and preserve non-claims for global time, synchronized clocks, fairness without a bound, liveness, safe retry, partition absence, remote deadline agreement, and distributed lease exclusivity.

`fabric_time::SchedulerRuntime<P>` owns the admitted `ExtensionTimeContext`, pure scheduler state, actual preallocated runnable/Ready backing, capacity accounting, and a narrow `SchedulerWakePort`. It previews the shared core law, stages exact phase-derived usage and fallible effect preparation, publishes state and capacity under exclusive ownership, and only then delivers an admitted Wake/Yield. The live adapter unparks the prepared occurrence-qualified thread; the independent deterministic adapter buffers tokens binding slot, generation and occurrence sequence for owner-validated consumption. Denied, stale, invalid, overflowing, replay-divergent, and preparation-error paths publish no work or accounting changes. A post-commit effect error is explicitly uncertain, never denial or automatic retry. Terminal retention equals the active-runnable limit; checked physical backing holds active plus retained records. Deterministic oldest-terminal reclamation leaves stable reusable slots without moving active work or growing backing. A generation high-water occurrence fence prevents stale callbacks from targeting fresh work after reuse; scheduler port/events and capacity-plan identity use the occurrence-fenced `v2` cohort. Other time ports and the base time profile remain `v1`.

Aspen combines several prior-art lines without adopting them as compatibility targets:

- Synit / the Syndicated Actor Model inspire the dataspace interaction model.
- Spritely Goblins inspires the vat/object-capability execution model.
- Trellis provides verified finite choreography and the `job_dag` dependency/topological-order helpers. Aspen's two consensus paths, the replicated Raft in `fabric_consistency::raft` and the single-process control registry in `raft_control_plane`, are in-tree implementations that do not call Trellis.
- Preserves provides the canonical value and schema boundary.

## Layer map

```text
Nickel config / policy manifests
        |
        v
Typed Aspen config and artifacts
        |
        v
+-------------------------------------------------------------+
| molten-core                                                  |
| Pure fabric, envelope, capability, policy, and planning laws |
| In-memory semantic inputs; no Rust-layout identity claims     |
| Pure validation only: no IO, network, clocks, or scripting   |
+-------------------------------------------------------------+
| no_std kernel crates beside it: molten-raft-core (which uses |
| molten-core), molten-fastpath-core, molten-composition-core, |
| molten-reliability-model-core, molten-wasm-policy-core and   |
| molten-runtime-admission-core                                |
|                                                              |
| molten-preserves-core (canonical packed Preserves) and the   |
| kernels built on it: molten-capability-authority-core (which |
| uses molten-core), molten-protocol-session-core,             |
| molten-dataspace-core, molten-service-fsm-core,              |
| molten-coordination-core, molten-retention-core,             |
| molten-evidence-proof-core, molten-resources-core,           |
| molten-job-dag-core and molten-catalog-upgrades-core         |
+-------------------------------------------------------------+
        |                         |                         |
        v                         v                         v
Synit/SAM dataspace        Goblins-style vat/object     Trellis choreography
assertions/retractions     transactional actormap       + in-tree Raft / registry
Observe patterns           near/far refs, promises      protocol + control plane
        |                         |                         |
        +------------+------------+-------------------------+
                     v
+-------------------------------------------------------------+
| policy and evidence                                          |
| Basalt/UCAN, Nickel contracts, reviewed Steel predicates,    |
| Trellis predicates, Cairn receipts, Octet/Valence evidence   |
+-------------------------------------------------------------+
                     |
                     v
+-------------------------------------------------------------+
| adapters and molten-node-host                                |
| node state, typed local stores, local runtime, Iroh, Redb,   |
| Wasmtime/WASI, Steel, tracing, and CLI                       |
+-------------------------------------------------------------+
```

Seventeen `#![no_std]` + `alloc` kernel crates sit beside `molten-core` and hold pure cores that used to live in the root crate. `molten-raft-core` owns the replicated Raft transition. `molten-fastpath-core` owns the fast-path design model. `molten-reliability-model-core` owns the reliability workload, history and fault-profile models. `molten-wasm-policy-core` owns Wasm component admission, profile and optimization policy, without Wasmtime. `molten-composition-core` owns composition property evaluation, and `molten-runtime-admission-core` owns the runtime ingress policy. `molten-preserves-core` owns the canonical packed Preserves law described below, and ten kernels build on its `PackedValue`. `molten-capability-authority-core` owns capability tokens, claims, authority admission, revocation cleanup and effect handles. `molten-protocol-session-core` owns protocol manifests, sessions and the sans-I/O protocol core; the shell binds its projection port to Trellis. `molten-dataspace-core` owns the runtime dataspace state machine, turns, predicates, envelopes and the runtime spine, and `molten-service-fsm-core` owns the service records, worker runtime, supervision, node service state machine and lifecycle on top of it. `molten-coordination-core` owns the coordination primitives, the single-process control registry and coordination time. `molten-retention-core` owns the retention artifacts and GC decisions. `molten-evidence-proof-core` owns hash-chain, signed, provenance, traceability, hardening, drift and proof-trace evidence. `molten-resources-core` owns resource governance, and `molten-job-dag-core` owns the job DAG model, planning and remote-execution admission. `molten-catalog-upgrades-core` owns the catalog, upgrade, plugin, secret-policy and peer bootstrap cores. `molten-raft-core` depends on `molten-core` for its `consensus_recovery` core, and `molten-capability-authority-core` depends on it for the nominal reference domains. The Tokio, Iroh, Redb, Syndicate, file, JSON and `IOValue` shells stay in `src/` at the old facade paths and map kernel refusals to `Failure` or the Wasm `Denial` at that boundary. The ten kernels on `molten-preserves-core` changed some public root types to `PackedValue`; their extraction changes list each changed signature and caller. A `<kernel>-no-std` flake check for each crate enforces the boundary with plan freshness, a linked-crate allowlist, compile probes and a source scan. As with `molten-core`, that rules out ambient OS input/output in a kernel at compile time only; it does not prove the kernel's logic correct or replace runtime authority gates. See [`no_std` kernel crates](modularity-boundaries.md#no-std-kernel-crates).

## Core envelope spine

The envelope is the stable boundary object for runtime communication. It carries sender identity, routable subject, Preserves body, blob/content references, capabilities, and evidence references.

Required properties:

- Preserves canonical bytes define boundary identity.
- Blake3 hashes are over canonical Preserves bytes, not Rust memory layout or debug formatting.
- Large payloads use Preserves metadata and content references; the bytes may live in Iroh blobs or another store.
- Core validation is deterministic and side-effect free.
- Runtime playback identity includes artifact ids, dependency closure hash, initial state hash, schema refs, policy refs, handler profile id, seed or recorded effect-log hash, and relevant runtime/tool versions.

r[impl molten.runtime_spine.no_std_preserves_packed_kernel] The canonical packed Preserves law lives in the `#![no_std]` + `alloc` crate [`molten-preserves-core`](../crates/molten-preserves-core/src/lib.rs): the `PackedValue` model, the canonical encoder (`0x80..0xB7`, byte-identical to `preserves::PackedWriter` without annotations), the strict bounded decoder that accepts exactly canonical encodings (minimal lengths and integers, binary64 floats, sorted unique set elements and dictionary keys, no annotations or trailing bytes, explicit byte/depth/node/width ceilings), the allocation-free shape preflight, lowercase-only `blake3:` content references, domain-separated BLAKE3 derivation, the single `<none>`/`<some "blake3:...">` optional-reference encoding, and the `Embedded`-aware bounded structural walker. `src/preserves/` is a thin `std` bridge: it keeps Preserves text syntax and converts between `preserves::IOValue` and `PackedValue` with explicit stacks, and Hegel differential properties check its bytes, digests, and strict-decode decisions against `preserves = "5.0.0-rc.10"`. The kernel establishes byte-level wire determinism only; it grants no authority and does not replace Preserves schema authoring.

Communication surfaces that need canonical Preserves representations include:

- actor and dataspace messages,
- dataspace assertions and retractions,
- choreography protocol messages,
- Raft command and transport envelopes,
- Wasmtime hostcall messages,
- Steel/runtime API boundary values,
- policy decisions,
- receipts and evidence references,
- durable records whose identity matters.

## Runtime reference boundaries: BEAM/OTP and Lunatic

BEAM/OTP and Lunatic are design references only. Aspen borrows patterns, not protocols or APIs:

- BEAM/OTP-style actor lifecycle maps to Aspen actors/services with explicit envelope, policy, and evidence boundaries.
- OTP supervision maps to Aspen supervisor-policy receipts and lifecycle evidence, not Erlang/Elixir supervisor behavior compatibility.
- Mailboxes map to admitted envelope queues and dataspace observations; envelope identity remains canonical Preserves bytes plus Blake3 refs.
- Links and monitors map to explicit lifecycle assertions, failure receipts, and policy-gated restart decisions.
- Scheduling guidance maps to deterministic turn boundaries and replayable traces, not BEAM scheduler semantics.
- Lunatic-style Wasm ergonomics map to Wasmtime hostcalls that must enter through Aspen admission gates and deny ambient WASI by default.

Aspen does not claim BEAM distribution compatibility, OTP behavior compatibility, Erlang/Elixir API compatibility, Lunatic API compatibility, or wire/protocol compatibility with those systems. Any borrowed pattern must be described in Aspen-specific terms: envelope shape, capability authority, policy admission, evidence refs, adapter effects, and deterministic replay boundaries.

## Dataspace layer: Synit/SAM-inspired

The local runtime is based on reactive conversational state rather than only one-shot messages.

Key concepts:

- **Assertions**: facts maintained by an actor/session/facet/live reference.
- **Retractions**: withdrawal of previously asserted facts.
- **Observe patterns**: subscription assertions over Preserves patterns.
- **Automatic cleanup**: assertions are retracted when their owner dies, disconnects, or loses authority.
- **Turn semantics**: one event enters an actor, pending actions accumulate, policy gates run, then actions commit or roll back as a unit.
- **Service dependency assertions**: demand, readiness, failure, restart, and exposed service objects are represented as dataspace facts.
- **Record patterns**: a subscription may declare a record pattern instead of one exact value. The pattern declares a
  record label and its declared field positions, and each declared position carries a sub-pattern. The match is
  at-least: a candidate that carries additional undeclared structure still matches, while a missing or mistyped
  declared position fails the match and leaves no binding behind. The declared positions increase in Preserves order,
  the bindings arrive in that order, and a failed sub-pattern discards the bindings the visit produced. The admitted
  bounds are a maximum number of declared positions, a maximum record nesting depth, and the existing binding byte
  limit; a pattern outside the bounds is refused when the subscription is registered, before it routes a delivery.
  Pattern matching decides routing only: it never computes an identity, a receipt hash, or a canonical value ref, and a
  matched record keeps one unchanged canonical value.
- **Reference introductions**: a message must not embed a reference the peer has not been introduced to. The introduced set for a remote session is the session's bootstrap references plus the references its live assertions name, so withdrawing the last assertion that introduced a reference withdraws the introduction. A delivery that carries an unintroduced reference is denied before it is applied, and the denial names the unknown reference. The peer-visible surface is unchanged: the denial is recorded as evidence rather than answered with a protocol-level error reply.
- **Service demand**: demand is a retractable assertion owned by the demanding scope, carrying the service, the demand form, the demander, and the operation identity. Demand is deduplicated per owner and service, so one demander cannot double-count its demand, and two demanders of one service are two live demands. Dependency-gated demand waits for the declared dependencies; force-run demand bypasses that order only because the record declares it. When one owner asserts both forms for one service, force-run takes precedence by an explicit ranking of the forms, never by the order or sort position of the records. Withdrawal of the last live demand makes shutdown eligible, and the normal shutdown admission, resource, and receipt gates still apply. A restart request stays a message: it never creates, extends, or satisfies demand. Demand is coordination state, not authority: it cannot start work by itself and it proves no provider exists. No capacity is inferred from concurrency.

A normal local exchange should look like:

```text
actor receives event
  -> computes pending assertions/messages/effects
  -> pure validation and policy admission
  -> commit turn
  -> dataspace routes assertions/retractions/messages to observers
```

The dataspace is the default path for ordinary actor traffic. Raft is not used for ordinary actor messages.

Assertion notifications are visibility-coalesced by canonical value. Per-owner
assertion records remain, so ownership and retraction evidence stay exact, but
an observer receives one notification per visible value regardless of how many
owners hold it. A retraction notifies only when the last owner withdraws, and a
retraction from an actor that does not hold the assertion rolls back before
commit. `Observe` registration delivers one notification per distinct matching
value. This rule changes visible notification count only: it grants no authority,
ownership, retention, delivery, or whole-system correctness claim, and the
reference harness keeps per-owner bag counting while parity compares visible
notifications.

Facet owner scopes are nested lifetime owners for assertions, observers, and
child facets under one actor. A facet records its parent, running or stopped
state, and an optional stop-handler ref. Stopping a facet is one staged turn:
running child facets stop depth-first, then the stopping facet's assertions and
observers are removed, the facet is recorded as stopped, and its stop handler is
reported last. Stopped facets remain as tombstones: they accept no new
assertion, observer, retraction, or child, and cannot be restarted. A crash
cleanup removes the same facet-owned state and the facet records without
running any stop handler. Facets grant no additional authority; they are an
ownership and lifetime mechanism over the same dataspace state.

The committed-change stream is a fourth, narrow observation surface, distinct
from dataspace `Observe`, from durable delivery, and from the world-promotion
outbox: it records committed service transitions only, never a speculative
callback. A cursor identifies a position by service identity, stream epoch,
revision, and event ordinal. Where one storage owner controls the state and the
event, the owner advances the state, the event, and the stream position
together; the stream never implies an atomicity across independent stores. A
subscription is bounded. A cursor before the oldest retained event reports an
explicit retention gap, including an evicted ordinal within a partially retained
revision; the first retained ordinal remains inclusive. An empty or untrimmed
stream accepts its start cursor. A cursor from a prior epoch is rejected rather
than remapped. A snapshot plus its watermark cannot miss a committed change. A
replayed event keeps one stable identity, so a resumed subscriber deduplicates
it exactly. Possessing an event, a cursor, or a stream position authorizes
nothing: reading the content an event references still requires the existing
current capability checks.

The world-fault v2 profile exercises subscriber restart after publication but
before acknowledgement using the committed-stream APIs. It retains only the
acknowledged cursor, requires complete bounded replay and exact identity dedup,
and binds the observations into the canonical fault receipt. This deterministic
in-process exercise does not establish OS-crash or storage-durability behavior.

The `runtime-spine-committed-turn-v1` logical restore composes the existing
`RuntimeState` owner with capability-derived ledger/Redb stores, measured process
cohorts, current-admission fencing and activation-last records. It restores
committed facets/assertions/observers, pending-message scheduling, logical time,
RNG and effect sequence without dispatching unresolved requests. It does not
resume the daemon, system extensions or the separate fabric scheduler. See
[logical execution snapshots](world-execution-snapshots.md).

For multi-node reactive state, the `#![no_std]` federated dataspace state machine in
[`crates/molten-dataspace-core/src/federated/`](../crates/molten-dataspace-core/src/federated/machine.rs)
owns capability-checked interest filters, atomic per-facet disconnect/expiry/revocation
cleanup, monotonic session-generation fencing, range-based set reconciliation, and
signed-digest anti-entropy. Its live shell, `FederatedDataspaceShell` in
[`src/remote/dataspace/federated/`](../src/remote/dataspace/federated/mod.rs),
drives Aspen-scoped `/iroh-gossip/1` with plaintext `PeerData` and stock
`GossipAddressLookup` strictly suppressed so peer addressing stays confined to
`molten-iroh-mesh-relay-v1`'s per-scope encrypted hints.

## Vat/object layer: Goblins-inspired

The public local runtime model remains Syndicate/SAM-style: actors, entities, facets, assertions, retractions, `Observe` patterns, and turns. A vat is an optional internal execution structure that a Rust, Wasm, or Steel actor/service may host when it needs fine-grained object-capability state.

A vat is a local event-loop/object territory with a transactional actormap. It groups objects that are near to each other, meaning they can call each other synchronously during one actor turn. Anything outside that vat is far and must be called asynchronously.

Key concepts:

- **Vat**: local object territory hosted inside an actor/service; not the public actor model itself.
- **Actormap**: transactional mapping from object references to behavior/state.
- **Near reference**: same vat; synchronous call allowed inside a turn.
- **Far reference**: different vat/actor/process/machine/sandbox/session; asynchronous call only.
- **Promise/vow**: result of a far call.
- **Promise pipelining**: bounded queued calls against unresolved future references.
- **Revocable/attenuated proxy**: narrows authority, logs use, rewrites/filters payloads, or cancels access.
- **Rights amplification**: sealer/unsealer or branded-token pattern for private cooperation without ambient identity checks.

Benefits of the vat/actormap structure:

- **Local synchronous programming without distributed blocking**: near objects can use direct call/return ergonomics, while far references remain explicitly asynchronous.
- **Cheap transactional rollback**: object state changes and pending outbound actions commit only if the enclosing turn succeeds.
- **Clear authority boundaries**: references are capabilities; if an object does not hold a reference, it has no ambient path to that authority.
- **Better failure containment**: a failed near-call chain rolls back to the previous actormap instead of leaving half-mutated object state.
- **Efficient high-latency operation**: promise pipelining lets callers queue work against future far references without extra round trips.
- **Revocation and attenuation as ordinary object structure**: proxies can narrow, log, transform, or cancel authority without rewriting the target object.
- **Persistence and upgrade hooks**: object snapshots can preserve the authority graph and apply explicit upgrade recipes.
- **Time-travel debugging**: turn traces plus actormap deltas make it possible to replay and inspect object state at prior turns, subject to debugging authority.

Turn rollback includes object state:

```text
start turn with committed actormap
  near calls update transactional view
  far sends and dataspace actions are pending
  if admitted and successful: commit delta + pending actions
  otherwise: discard delta + pending actions
```

The first local vat fixture is available as `molten test vat run-fixture --out target/vat.preserves` and `molten test vat show target/vat.preserves`. It emits canonical `<vat-fixture-run-v1 "molten.runtime.vat-fixture-run.v1" ...>` evidence that binds Trellis runtime predicate receipts for near/far call admission, actormap commit/rollback, bounded promise pipelining, and revocation cleanup. `molten test vat snapshot-fixture --out target/vat-snapshot.preserves` emits `<vat-snapshot-v1 "molten.runtime.vat-snapshot.v1" ...>` evidence that binds snapshot authority predicates, proving a snapshot cannot claim authority refs outside the held/admitted authority graph. `molten test vat restore-fixture --out target/vat-restore.preserves` emits an admitted schema-rename upgrade recipe plus a missing-recipe denial so restored object schemas remain explicit and deterministic. `molten test vat promise-fixture --out target/vat-promise.preserves` records pending-to-resolved, pending-to-broken, cancellation, timeout, terminal-mutation denial, and stale-pipeline-cleanup evidence for far-call promises/vows. `molten test vat ambient-authority-fixture --out target/vat-authority.preserves` records deny-by-default filesystem, network, clock, process, dataspace, store, blob, consensus, choreography, and host-resource authority attempts for a newly spawned object, plus an explicit endowed/admitted clock pass. `molten test vat rights-fixture --out target/vat-rights.preserves` records private sealer/unsealer rights amplification: a matching brand can recover sealed authority, while a wrong brand or over-broad recovery is denied. `molten test vat distributed-ref-fixture --out target/vat-distributed-ref.preserves` records session-scoped far-reference lifetime evidence: live session use, disconnect cleanup, admitted handoff replacement, stale descriptor denial, and pending-call failure requirements. The fixtures are local runtime evidence only; they do not claim Goblins, OCapN, or CapTP compatibility and do not grant transport, authority, policy, resource, provenance, or persistence trust.

## Choreography layer: Trellis-backed protocol shape

Choreography describes legal multi-party workflows. It does not implement transport and does not replace the dataspace.

Flow:

```text
Molten protocol manifest / DSL
        |
        v
role, label, payload registries
        |
        v
Trellis GlobalChoreo
        |
        v
Trellis projectability gate
        |
        v
Trellis LocalChoreo per role
        |
        v
dataspace-backed endpoint interpreter
        |
        v
protocol-session gate receipt
```

Installed protocol manifests emit canonical install receipts, projected endpoint records, session-state records, protocol-message records, and per-operation receipts. Completed lifecycles can be replay-gated with `<protocol-session-gate-receipt-v1 "molten.protocol.session-gate-receipt.v1" ...>` receipts that recompute install/operation evidence and bind terminal state refs. The node-control live workflow helper uses the same gate receipt to model bundle handoff, apply evidence, and ack/reconcile evidence as a sender/receiver protocol. These receipts are operational/replay evidence only; they do not grant authority, policy admission, resource rights, provenance, or transport trust.

Use choreography for:

- protocol installation workflows,
- capability negotiation,
- client/worker/auditor flows,
- reviewed dynamic predicate flows,
- artifact publication workflows,
- workflows that call into consensus-backed control-plane operations.

Do not use choreography to define Raft internals. Choreography may orchestrate a consensus operation, but the Raft protocol itself is owned by the consensus layer.

## Consensus layer: in-tree Raft and the in-process control registry

Consensus is scoped narrowly to control-plane state. Aspen has two in-tree consensus paths; neither calls Trellis, which backs choreography projection and the `job_dag` helpers only.

| Path | Implementation | Callers | Read modes |
| --- | --- | --- | --- |
| Replicated Raft (static & dynamic Multi-Raft) | the `no_std` `molten-raft-core` kernel (`live-raft-static-v1`, `live-raft-static-5-v1`, and default-denied single-server §4.1 `live-raft-dynamic-v1` plus Multi-Raft `(group_id, profile_id, generation)` routing keys) behind `fabric_consistency::raft` and `crates/molten-raft-runtime/src/{multiraft,coordination}/` (`MultiRaftNodeHost`, `ReplicatedCoordinationBackend`): election, replication, leader read index, snapshots, recovery, learner catch-up, and rejoin across replicas | reliability service hosts, collaboration-scope services, replicated coordination (`ReplicatedCoordinationBackend`), authoritative membership/placement epochs | `ReadMode::Linearizable` through the leader read index (retryable until the leader commits a current-term entry) and `ReadMode::LocalStale`; `ReadMode::Lease` is denied fail-closed |
| In-process control registry | `raft_control_plane` (`crates/molten-coordination-core/src/roster/`) and `LocalOnlyCoordinationBackend` (`crates/molten-raft-runtime/src/coordination/`): one `ControlRegistryRuntime` that appends, commits and applies control-registry commands inside one process, with no replicas and no quorum | local-only coordination runtime (`CoordinationRuntime.raft`), `molten test coordination`, `molten raft run-fixture`, local job-schedule workflows | `local-committed` (that instance's committed state, authoritative only inside it) and `local-stale` (non-authoritative); `linearizable` is denied because there is no replicated read index |

The `live-raft-dynamic-v1` single-server (§4.1) design model is exhaustively checked in [`verification/tla/AspenRaftDynamic.tla`](../verification/tla/AspenRaftDynamic.tla) via [`verification/tla/dynamic-raft-campaign.mjs`](../verification/tla/dynamic-raft-campaign.mjs) (39.7M distinct states across four positive baselines with 0 errors and 0 queued states, catching 4/4 mandatory safety mutants); this bounded model evidence does not prove the Rust implementation or grant production admission. See [dynamic Raft membership and Multi-Raft](distributed-system-fabric.md#dynamic-raft-membership-live-raft-dynamic-v1-and-multi-raft).

The control registry's predicate receipts (`registry-append-consistency`, `registry-local-commit`, `registry-commit-advancement`, `registry-committed-read`, `registry-snapshot-restore`) carry the `in-process-registry` evaluator check and record only what that process computes. Its commit receipts name no quorum. Protected coordination operations are admitted with `local-committed`, and denied with `local-stale` or `linearizable`. Coordination state is held by that one process; it is not replicated control-plane state. The `raft` engine descriptor and group manifest still describe the Raft algorithm profile, which is model-only, denied for production and caveated `in-process-model-does-not-prove-live-quorum`; they do not make the in-process registry serve linearizable reads.

The replicated Raft transition is pure and lives in the `no_std` `molten-raft-core` crate, which depends on `molten-core` without default features for `consensus_recovery`. The kernel receives canonical identities (election timers, snapshots, recovery barriers, entries, recovery corpora) through its `identity::ReplicaIdentity` port. The `fabric_consistency::raft` shell in the root crate binds that port to BLAKE3 over canonical packed Preserves records. The shell also keeps Tokio timers, Iroh transport, Redb durability, the effect executor and the live services, and maps each kernel `ReplicaError` back to `Failure` by class: `Invalid` to `InvalidHarness`, `MalformedObservation` to `Classified(MalformedObservation)`, and `Encoding` to `Preserves`. The fast-path design model is a separate `no_std` kernel, `molten-fastpath-core`. Its shell, `fabric_consistency::fastpath`, maps every `Rejection` to `Classified(MalformedObservation)`.

Long-running reliability and collaboration hosts use [explicit snapshot, duplicate-window and ingress bounds](distributed-system-fabric.md#long-running-raft-service-bounds). A full deduplication snapshot must fit the admitted protocol frame before service effects begin; durable compaction keeps the complete suffix in individually bounded records and requires a completion footer before retirement or truncation.

The in-process engine descriptor advertises only `local-committed` and `local-stale` reads with local committed-state currentness; engine admission rejects requests for linearizable reads. Its construction and model switchover use the local-committed capability. A group manifest's Raft algorithm contract is separate from the selected implementation's supported modes and is not evidence that this registry implements a replicated read index.

Use consensus for:

- installed protocol registry,
- Raft group membership,
- capability/policy version registry,
- durable receipt indexes,
- replay/session sequence ledgers,
- configuration and admission-policy updates (linearizable only on the replicated path),
- explicit control-plane locks or leases (today on the in-process registry).

Do not use consensus for:

- normal actor messages,
- ordinary choreography step traffic,
- blob transfer,
- gossip fanout,
- local-only dataspace assertions.

Consensus commands are canonical Aspen command envelopes. Both state machines are deterministic and side-effect free; adapters persist logs/snapshots and publish resulting facts only after admission and commit.

## Storage faults and recovery

r[impl molten.fabric_durability.storage_fault_outcomes] A durable mutation reports one typed persistence observation to the pure core (`fabric_durability::storagefault`): not applied, applied and process-visible, synchronization observed, outcome unknown, or corrupt or inconsistent. The core acknowledges durability only when the observation satisfies the requested level. A Redb commit error is an unknown outcome, never success, because an `fsync` or commit error does not prove that no bytes reached storage.

An unknown outcome, corruption, a snapshot payload whose BLAKE3 identity does not match, or a Redb repair at open quarantines the `RedbDurableStateAdapter`. A quarantined adapter serves only status and an explicit reopen. Its last acknowledged state never advances, and retrying the failed call never clears quarantine. `reopen_and_reconcile` closes and reopens the store and compares the read-back with one of three references:

- the adapter's last acknowledged state;
- a supplied reference, such as one established by protocol recovery;
- the store's own consistency, for a store with no reference (records decode, the recovery evaluation admits, and payloads match).

The adapter serves again only after a fresh transaction rewrites the reconciled content and observes its own synchronization, because a same-boot read-back may come from page cache rather than the medium. A local repair stays recorded after reconciliation.

Snapshot payloads are published through the pinned [Durable File Publication](https://seed.radicle.garden/z3tAR4For7qw8ZirkJzoDw1VNDDLM.git) contract. The payload is staged, synchronized, published without replacement under its content-addressed name, and its parent directory synchronized before the snapshot metadata commits. A failed parent synchronization leaves the payload visible with unknown durability; the metadata is withheld and the adapter quarantines until reconciliation. A retry then verifies the existing destination's identity before committing metadata.

Several snapshot identities can share one content-addressed payload. Retirement commits every superseded metadata row first, then deletes each unreferenced content identity once; a payload still referenced by any retained snapshot is preserved.

Local database repair restores structure; it does not prove that a Raft replica retained committed history. The pure `consensus_recovery` core in `molten-core`, which `molten-raft-core` calls during rejoin repair, makes several decisions from Raft facts keyed by term and index:

- It repairs entries, never truncating a committed one. It removes an entry only when a quorum of voters lacks it, and waits when commitment is unknown.
- It fences a lost term and vote record instead of copying a peer's.
- It accepts a snapshot repair only with one content identity at a committed index.
- It evaluates participant-scoped recovery progress as pass, fail, not-evaluated, or incomplete.
- It admits a repaired participant as a voter only after storage serves, protocol reconciliation completes, the log or snapshot validates, membership is current, and the term and vote are resolved.

`RedbReplicaPort::plan_recovery` now carries `storage_admission` into the live replica state. A structurally reconciled repaired store starts as `ReplicaRejoin::Recovering`, not a voter. Election timeouts query admitted peers instead of campaigning. Recovering replicas answer recovery queries so an all-crashed cohort can recover without an existing leader; they deny client results and votes and do not acknowledge ordinary replication, snapshots, or quorum reads.

The canonical recovery protocol pages at most 128 entries per message and assembles at most 4,096 held entries per peer. Reports bind the retry round, complete log corpus, durable commit boundary, snapshot identity, term, group, generation, configuration, fencing epoch, and sender. A changed observation restarts that peer's pagination. The receiver checks contiguous coverage and recomputes the complete corpus identity before using absence as evidence. Duplicate, incomplete, oversized, and conflicting reports cannot establish recovery admission; a compacted index is unknown, not absent.

The shell executes entry fetch/replacement, quorum-proven uncommitted suffix removal, and snapshot installation through the existing persist/flush/restore effects. It never replaces readable locally committed history. A single available committed source may repair data while authority remains blocked; absence-based truncation and voting admission require the independent reporting set and term barrier. Repairs require another peer observation before admission. Matching quorum-held uncommitted entries may remain without being declared committed. Peer snapshot repair retains every above-boundary entry for per-index reconciliation even when the repaired prefix mismatches. The port persists that retention disposition before snapshot metadata, so restart preserves the same unresolved evidence; ordinary snapshot installation keeps its matching-boundary disposition. Unreadable, malformed, or term-regressed durable histories that cannot pass structural replay remain denied rather than being guessed or silently reset.

The suspect participant never counts itself toward the reporting set: observations must intersect every possible commit quorum without relying on the repaired copy (both other voters in this three-voter profile). Peer-held entries beyond reported commitment remain part of reconciliation; an unreadable local slot cannot attest absence of an entry a peer still holds. After initial term discovery, the shell persists a higher-term self-vote barrier and queries peers again. Recovering peers join the same negotiated barrier instead of endlessly advancing competing terms. Old-term leaders and delayed old-term replication cannot establish new commitments dependent on the lost copy after that barrier. Higher-term traffic invalidates the barrier observations. Partial pagination survives election timeouts; changing peer corpora still restart observation, so progress requires the declared stable recovery window rather than promising admission under arbitrary continuous churn.

The recovery-required bit is part of the durable hard-state record, including startup and higher-term writes. Clean restart before admission therefore cannot erase suspicion. After repaired-store reconciliation, the shell atomically clears that bit while persisting a conservative self-vote before moving to `VoteFenced`; voting becomes available only in a strictly later term. A durable log or snapshot term above the recovered hard-state term also forces this path. Durable or application effect uncertainty stops the replica pending reopen and read-back. Transport send errors instead produce bounded typed failure observations, continue the remaining effects and timers, and degrade aggregate health without manufacturing successful-send evidence. Aggregate health distinguishes `recovering`, `vote-fenced`, and `stopped` from healthy service.

Every durability or application-effect batch holds that marker durably before changing data, including batches begun by an otherwise healthy voter. Intermediate hard-state writes retain it. Only a fully completed batch whose next state is not recovering writes the exact planned term and vote with the marker cleared. Thus a failed flush followed by an ordinary clean process close cannot evade admission merely because the next Redb open needs no repair callback. These intent/clear writes count toward the admitted effect budget; an over-budget batch is denied before any port call.

Storage-fault receipts bind the candidate, Aspen profile, Redb version, kernel, filesystem, mount options, device profile, and fault schedule. They fail closed when a cohort identity is missing or changed. They state that local repair, checksums, and passing campaigns do not prove arbitrary hardware, kernels, filesystems, schedules, or whole-cluster safety, liveness, or release readiness.

## Policy and evidence

Every trust-boundary action is admitted before side effects occur.

| Need | Mechanism |
| --- | --- |
| Static declarative config, schema, resource, ability, adapter policy | Nickel contracts |
| Reviewed dynamic predicates or trusted callables | Steel contracts |
| Capability-bearing request enforcement | Basalt / UCAN |
| Bounded predicates and verified primitives | Trellis |
| Receipt validation | Cairn |
| Function/module/provenance evidence | Octet / Valence |

The current harness implementation makes this boundary explicit for the early Preserves deny-rule policy fixture: before any runtime turn or effect request, it canonicalizes the static policy snapshot, derives deterministic Nickel static source/export refs using `nickel-lang`, validates a Basalt Nickel contract envelope, and emits `<policy-gate-v1 "molten.harness.policy-gate.v1" ...>` evidence with a bound Basalt preflight receipt. Report validation rejects missing, stale, or tampered policy-gate evidence, and unreviewed Steel/dynamic predicate records are not accepted as static policy data. Steel may orchestrate through public runtime APIs, but must not bypass the envelope spine, admission gates, or receipt emission.

Authority evidence is canonical and explicit. `<authority-identity-v1 "molten.authority.identity.v1" ...>` records principal/node/actor/service/session/artifact/execution ids and key/parent/metadata refs, but names and ids alone grant no authority. Trust-boundary requests use `<authority-context-v1 "molten.authority.context.v1" ...>` records with scoped capabilities, delegation/key/policy/evidence refs, attenuation, expiry, and revocation refs. Admission emits `<authority-receipt-v1 "molten.authority.receipt.v1" ...>` receipts for pass/denial/expiry/revocation/cleanup/replay; `<authority-revocation-v1 "molten.authority.revocation.v1" ...>` targets keys, principals, delegations, capabilities, live refs, handler bindings, sessions, artifacts, and authority contexts. Gatekeeper resolution returns scoped `<authority-live-ref-v1 "molten.authority.live-ref.v1" ...>` values and cleanup retracts authority-bound assertions when revocation is effective.

Resource governance is separate from data authority. `<resource-grant-v1 "molten.resources.grant.v1" ...>` and `<resource-consumption-v1 "molten.resources.consumption.v1" ...>` bind operational quotas for turns, fuel, memory, mailboxes, assertions/subscriptions, blobs/storage/network, effect calls, trace bytes, remote fetches, and job slots; a grant limits work but does not grant access to data or capabilities. Deterministic backpressure emits `<resource-receipt-v1 "molten.resources.receipt.v1" ...>` for consume/throttle/deny/cleanup decisions, bounds mailbox overflow without silent drops, enforces turn/assertion/adapter/job budgets, and uses `<resource-scheduler-v1 "molten.resources.scheduler.v1" ...>` for OS-timing-independent fairness.

Scoped chain hashing adds tamper-evident continuity only where an evidence profile asks for it. A `<chain-link-v1 "molten.evidence.chain-link.v1" ...>` commits to a specific `(scope, id, epoch)`, previous link ref, payload ref, context refs, producer ref, Trellis predicate ref, and checks; its ref is the Blake3 hash of the canonical Preserves link bytes. Payload refs are not rewritten by linking. Append, verify, and checkpoint receipts now bind canonical `<chain-predicate-receipt-v1 "molten.evidence.chain-predicate-receipt.v1" ...>` artifacts for bounded Trellis predicates covering genesis/append validity, no-gap segments, no-fork policy, anchor descent, and checkpoint range coverage. Harness pass gate receipts embed a scoped local chain evidence bundle that binds the report ref, suite ref, final state ref, chain verify receipt, range predicate, anchor descent, and checkpoint freshness before emitting pass evidence. They also embed actor-scoped turn journals: one local chain per primary actor/session, binding each turn observation to step/input, admission, effect-log, trace, before-state, and after-state refs without introducing a global actor-message head. Chunk-store publication lineage uses the same scoped model: `<chunk-lineage-v1 "molten.chunk-store.lineage.v1" ...>` binds manifest refs, chunk-root refs, chunk-store receipts, Iroh publish/fetch ticket evidence, chain links, verify receipts, and predicate receipts per manifest/root. Iroh chain exchange wraps scoped segments and checkpoint artifacts in `<chain-segment-bundle-v1 "molten.evidence.chain-segment-bundle.v1" ...>` values; fetch/import verifies canonical refs, continuity, predicates, checkpoint bindings, and fork policy locally before any ledger import. Multiple scoped chains can advance independently for evidence ledgers, turn journals, artifact publication, or control-plane checkpoints; this is not a cryptocurrency, fork-choice system, or global total order for actor messages.

r[impl molten.preserves_rail_toolkit.check_sets] Check lists inside receipts (`<checks [<check name status> ...]>`) are producer-described labels, not independent verification. In most record families every status is a constant `pass` written on the path that produced the receipt; on a denial path a label such as `commitment-mismatch` or `cleanup-denied` with status `pass` records which denial was taken, not that the denied operation passed. Shared parsers such as `preserves_rail::require_checks_present` and the rewrite, catalog and schema helpers verify that required names are present, which establishes record shape only. Admission uses the record's decision, exact references, current authority and separately validated observations; a check name or a constant `pass` never substitutes for them. Where a family computes a status from its inputs (node runtime source gates, Iroh endpoint admission) the producer says so, and a consumer that relies on a computed status (authority admission, delivery idempotency) checks the value explicitly.

The [capability qualification report](capability-qualification-report.md) validates
actual source/build/profile-bound artifacts separately from implementation
coverage. Its executable harness-simulation family cannot qualify live Raft,
durability or cross-host families; missing evidence remains visible. Report
readback invokes the independently admitted selected binary, not caller-written
success fields, and grants no operation or release authority.

## Remote and storage adapters

The explicit [direct-stream profile](direct-lan-streaming.md) composes the
existing cross-process Iroh shell and registered transport effect port. The
pure core owns source budgeting and binding/bounds validation; the
application-owned protected-socket port resolves current operation authority.
Streaming uses bounded buffers, explicit acknowledgement/uncertainty and
observed cleanup without granting membership, scheduling, storage or VM
resume authority. Separate-process fixtures do not qualify two-host or
Kiln/Cloud Hypervisor operation.
Protected-service opening is conservatively effectful from its first poll:
cancellation or failure before a socket is returned remains uncertain even
when transport byte counters are zero. Supported cancellation owns bounded
cleanup; abandoning the caller's future does not manufacture cleanup evidence
or release an unobserved listener reservation or consumed registered request.

Iroh is the first remote substrate:

- `iroh-gossip` for envelope-sized messages,
- `iroh-blobs` for large immutable payloads.

(The unused `iroh-docs` dependency was removed from `Cargo.toml` during Phase 1 dependency deduplication; mutable replicated state is modeled through Molten's own Raft/dataspace/world-head rails rather than `iroh-docs`.)

Over this Iroh substrate, Aspen layers pooled multiplexed mesh transport, handle-rooted durable blob streaming, generalized cluster actor routing, and continuous daemon routing:

- **Pooled QUIC mesh and encrypted hints (`molten-iroh-mesh-pool-v2`, `molten-iroh-mesh-relay-v1`).** Pure `#![no_std]` pool and relay/hint laws live in [`crates/molten-core/src/fabric_transport/mesh_pool/`](../crates/molten-core/src/fabric_transport/mesh_pool/mod.rs) (`molten/mesh-pool/2`) and [`crates/molten-core/src/fabric_transport/mesh_relay/`](../crates/molten-core/src/fabric_transport/mesh_relay/mod.rs) (per-scope encrypted `SignedAddressHint` records that keep `molten-iroh-direct-lan-stream-v1` fail-closed against relay/discovery fallback). The live pooled shell lives in [`crates/molten-fabric-transport/src/mesh_shell/`](../crates/molten-fabric-transport/src/mesh_shell/mod.rs).
- **Handle-rooted durable `/iroh-bytes/4` and `LiveMeshTransferAdapter`.** [`DurableBlobProtocolHandler`](../src/content_store_adapter/live/iroh/serve.rs) anchors blob persistence strictly through an open `cap-std` directory handle (`PersistentBlobStore`), enforcing pre-chunk Basalt/UCAN authorization and pre-write `DirectOnly` path affinity while offloading payloads above 64 KiB to compact BLAKE3 references over control streams. [`LiveMeshTransferAdapter`](../src/content_replication/live_mesh/adapter.rs) executes deficit repairs over `/iroh-bytes/4` with strict post-submission `Uncertain` reconciliation holds.
- **Generalized actor mesh and live membership (`ClusterActorRouter`, `MeshMembershipProvider`).** Generic `actor://<namespace>/<key>` URIs ([`crates/molten-core/src/addressable_actor/mesh/uri.rs`](../crates/molten-core/src/addressable_actor/mesh/uri.rs)) route through [`ClusterActorRouter`](../crates/molten-fabric-execution/src/cluster_router/mod.rs) against Raft-committed placement epochs supplied by [`MeshMembershipProvider`](../crates/molten-fabric-membership/src/live_mesh/provider.rs), which separates non-authoritative authenticated peer probes from Raft-committed epochs. See [generalized cluster actor mesh](addressable-actor-runtime.md#generalized-cluster-actor-mesh) and [live mesh membership provider](fabric-membership-placement.md#live-mesh-membership-provider).
- **Continuous event-driven daemon and `classify-v2` WAL recovery.** [`ContinuousDaemonRouter`](../src/node/daemon/listen/router.rs) and [`serve_control_live_continuous`](../src/node/daemon/service/continuous.rs) share one native `iroh::protocol::Router` mounting only implemented ALPN handlers (`molten/mesh-pool/2`, `/iroh-bytes/4`, suppressed `/iroh-gossip/1`, and optional `molten/fabric-wit-rpc/1` / `molten/observe/1` when supplied) with zero steady-state idle disk writes, while [`--unclean-restart classify-v2`](../src/node/daemon/lifecycle/recovery_v2/mod.rs) reconciles cleanly checksummed `node-wal-intent-v1` records, projects interrupted external intents strictly as `Uncertain`, and fails closed into [`crates/molten-playback/src/wal_quarantine/mod.rs`](../crates/molten-playback/src/wal_quarantine/mod.rs) on any corruption or mismatch (preserving legacy bounded `--max-ticks` and `--unclean-restart deny` / `classify` v1 unchanged). See [continuous event-driven daemon mode](nixos-service-module.md#continuous-event-driven-daemon-mode-and-classify-v2-wal-recovery).

Remote transport does not define semantics. Semantics come from envelope content, dataspace state, choreography endpoint state, consensus state, and policy/evidence gates. Nodes resolve persistent endpoint identity through canonical `<node-identity-v1 "molten.node.identity.v1" ...>` records and `<node-identity-receipt-v1 "molten.node.identity-receipt.v1" ...>` startup receipts that name key source class, endpoint id, backend refs, policies, drift/rotation decisions, and bootstrap/replay refs without exposing private key material; stable identity grants no capability by itself. Peer bootstrap then exchanges canonical `<peer-handshake-v1 "molten.peer.handshake.v1" ...>` records with identity refs, endpoint ids, feature vectors, resource limits, requested joins, and scoped capability offers. Negotiation emits `<peer-agreement-v1 "molten.peer.agreement.v1" ...>` plus `<peer-bootstrap-receipt-v1 "molten.peer.bootstrap-receipt.v1" ...>` evidence, selects the highest mutually admitted features, denies unsafe security downgrades unless policy allows them, and gates gossip/docs/remote-sync/protocol/job joins through explicit admitted capabilities; Iroh transport identity alone is not authority. The first federated pull-sync model keeps sync receiver-driven: peers can publish signed `<federation-announcement-v1 "molten.federation.announcement.v1" ...>` and `<federation-inventory-v1 "molten.federation.inventory.v1" ...>` hints, but receivers compute missing sets, verify local fixture signatures and content hashes, apply delegate/capability checks plus local resource/rate policies, and only then import artifacts with `<federation-receipt-v1 "molten.federation.receipt.v1" ...>` evidence. Chunk manifest announcements pull through the verified content-addressed chunk-store/Iroh path, and sync outcomes can be reflected as local federation status/import/denial dataspace assertions. Federation is not global Raft, a global dataspace, or push-import authority.

Local node-control lifecycle separates historical request provenance from current-run
observations. The pure node-runtime classifier consumes explicit run/startup, active-lock,
shutdown and control-receipt facts; the daemon gathers them through `DirectoryRoot`.
Canonical `node-control-run-v1` values bind state-root, startup and previous-run refs,
so successive runs remain distinct even when their startup bytes are identical.
`node-control-run-shutdown-v1` values bind the exact run, startup, shutdown and immutable
control receipt. Missing, unreadable or conflicting observations cannot prove stopped
state or authorize new shutdown effects. These records do not prove process termination
or crash durability.

An exact duplicate shutdown request returns its original result without executing again.
That result cannot stop a later run's control loop. Current completion remains valid
after a subsequently denied direct stop because readback follows the completion's
immutable control reference, not the mutable last-control file. Aggregate service denial
and lifecycle state are independent: pending work can deny a bounded service run after
the current shutdown completed. See the [node artifact reference](handbook/node-workflows/node-artifact-and-state-root-reference.md)
and [restart diagnosis](handbook/node-workflows/diagnosing-restart-and-lock-inconsistency.md).

Node-control ingress separates dedup acceptance from observed queue publication.
`molten_core::node_ingress` reconciles exact operation/request identities, publication
intent, inbox/queue/result observations, and quarantine without I/O. The shell reserves
dedup plus publication intent in one Redb transaction, records `publishing` before
no-replace inbox creation, and records `dispatching` before operation effects. A
reopened `reserved` intent with authoritative absence can publish; an exact inbox can
repair observation evidence without another enqueue. Matching immutable control
results suppress reexecution. Missing legacy intent, incomplete dispatch, conflicting
bytes, and unavailable observations cannot silently become successful delivery.
The delivery adapter serializes these effects through a capability-owned blocking
lease; ordinary contention does not produce a terminal ingress denial. Rejection or
unavailable request observations before reservation do not quarantine other requests.
Uncertain persistence after reservation does persist quarantine. Reopen alone does
not clear that quarantine; general storage repair remains owned by
`recover-from-storage-faults`.
These local observations do not prove power-loss durability, exactly-once external
effects, or consensus recovery.

Remote SAM dataspace traffic uses canonical `<remote-dataspace-envelope-v1 "molten.remote-dataspace.envelope.v1" ...>` records for message/assert/retract/observe actions and `<remote-dataspace-transport-receipt-v1 "molten.remote-dataspace.transport-receipt.v1" ...>` evidence for publish/deliver/deny decisions. The first implementation is a deterministic `iroh-local-gossip` adapter that stores canonical envelope bytes under an Iroh-shaped local transport root, validates declared blob refs before delivery, and applies delivered envelopes through the local runtime turn boundary. Live `iroh-gossip` publication uses the same envelope and receipt boundary; recorded delivery logs (`<remote-dataspace-delivery-log-v1 ...>`) are required for deterministic replay, and pass evidence can be summarized with `<remote-dataspace-gate-receipt-v1 ...>` binding envelope, transport, bootstrap, authority, resource, and turn-journal refs. Iroh endpoint/topic membership remains transport evidence, not actor authority. Delivered remote assertions are owned by the receiving session scope: admission resolves the declared owner session against a receiver-side session registry (`<remote-dataspace-session-v1 ...>` identities bound to receiver peer, topic, and generation), applies the assertion with that session scope as its runtime owner, and records the owning session ref in a canonical `<remote-dataspace-applied-assertion-v1 ...>` record so the owner is readable from evidence. An envelope whose declared owner is unknown or belongs to a closed session denies before staging, so cleanup cannot be undone by a late delivery. Session close or disconnect runs the normal owner-scope cleanup path for the session scope (lifecycle `<lifecycle-scope-cleanup-v1 ...>` receipt with `session` entity kind): session-owned assertions retract with matching observers notified, session-owned observers and pending messages drop together, and the session identity cannot be reused afterwards. Reconnection requires the peer to assert again under a fresh session identity; replaying a closed session's delivery log stays diagnostic and never resurrects assertions. Aspen makes no delivery-completeness claim: transport receipts bound published/delivered bytes, not that every admitted delivery reached every peer.

The direct Iroh protocol boundary is modeled as admitted router and framed-envelope evidence before it becomes a long-running service. `<iroh-protocol-router-receipt-v1 "molten.node.iroh-protocol-router-receipt.v1" ...>` records generationed ALPN install, replacement, removal, shutdown, stale-generation denial, and unsupported-ALPN denial decisions. `<iroh-framed-envelope-receipt-v1 "molten.node.iroh-framed-envelope-receipt.v1" ...>` records bounded bidirectional stream frame admission over canonical Preserves bytes, declared envelope refs, actual refs, peer/node ids, sequence, ALPN, and limit-profile evidence. `<iroh-stream-session-receipt-v1 "molten.node.iroh-stream-session-receipt.v1" ...>` lets local and remote unary or streaming service interactions share the same canonical request/response model while remote paths additionally bind frame receipts. These receipts follow the useful `iroh-examples` custom-router/framed-message and `irpc` interaction patterns only as references; Aspen does not claim API or wire compatibility, and transport receipts do not grant authority, policy, resource, provenance, source-gate, retention, execution, or deterministic replay trust.

Network diagnostics are evidence-only observations. `<network-diagnostics-report-v1 "molten.node.network-diagnostics-report.v1" ...>`, `<network-connectivity-probe-receipt-v1 "molten.node.network-connectivity-probe-receipt.v1" ...>`, `<network-port-mapping-receipt-v1 "molten.node.network-port-mapping-receipt.v1" ...>`, `<network-watcher-snapshot-v1 "molten.node.network-watcher-snapshot.v1" ...>`, `<metrics-snapshot-receipt-v1 "molten.node.metrics-snapshot-receipt.v1" ...>`, and `<external-diagnostics-bridge-receipt-v1 "molten.node.external-diagnostics-bridge-receipt.v1" ...>` bind NAT/UDP/direct/relay observations, connectivity probes, latest-state route/interface summaries, bounded redacted metrics, deny-by-default port-mapping decisions, and optional external diagnostics bridge admissions. Live-only observations must be marked non-replayable unless separately recorded, metrics labels are bounded/redacted, port mapping mutates only with explicit authority/policy/resource/operator evidence, and external service bridges stay disabled by default.

Operator gateway readback is read-only review UX over existing content-addressed artifacts. `<operator-gateway-read-receipt-v1 "molten.operator.gateway-read-receipt.v1" ...>`, `<operator-gateway-range-receipt-v1 "molten.operator.gateway-range-receipt.v1" ...>`, and `<operator-gateway-index-receipt-v1 "molten.operator.gateway-index-receipt.v1" ...>` bind read/index/range decisions, visibility policy refs, retention/redaction/reveal refs, normalized ranges, required chunk refs, and diagnostics. Every exposed byte range is mapped to chunk manifests and verified chunk refs before bytes are returned; protected commitments deny without reveal evidence, public indexes omit or redact hidden members, and gateway receipts cannot authorize pin, unpin, delete, install, execute, policy mutation, or any other side effect. The `iroh-gateway` range/index/MIME patterns are design references only, not Aspen's trust model.

Redb is the first local durable metadata store for:

- receipt indexes,
- replay/admission caches,
- protocol artifacts,
- local metadata,
- content-reference bookkeeping,
- later object/vat snapshot indexes.

Retention and GC are explicit evidence boundaries. `<retention-class-v1 "molten.retention.class.v1" ...>` records declare retention classes such as ephemeral cache, debug trace, replay snapshot, audit receipt, durable value, public artifact, private secret ref, upgrade rollback, and legal hold. `<retention-pin-v1 "molten.retention.pin.v1" ...>` binds object refs to sources, owners, reasons, expiry refs, policy refs, and evidence refs; mutable names or absent aliases never prove deletion eligibility. Before a destructive action, Aspen builds a bounded `<retention-reference-index-v1 "molten.retention.reference-index.v1" ...>` over active pins, retained receipt dependencies, tombstones, remote cache refs, and evaluation cache refs. Operators can inspect an object with `<retention-candidate-explain-v1 "molten.retention.candidate-explain.v1" ...>`, a read-only discovery artifact that lists known pins, evidence admissions, remote clearances/imports, GC plans, applies, executions, audits, receipts, and tombstones without mutating retained content or granting deletion authority. `<retention-candidate-bundle-v1 "molten.retention.candidate-bundle.v1" ...>` packages the explain artifact plus referenced local plan/apply/execute/audit/receipt/tombstone artifacts into a review handoff directory while remaining evidence-only. `<retention-candidate-bundle-profile-v1 "molten.retention.candidate-bundle-profile.v1" ...>` records whether an export is internal full-fidelity, public deny-sensitive, or diagnostic with redacted review copies. `<retention-candidate-bundle-verify-v1 "molten.retention.candidate-bundle-verify.v1" ...>` verifies that the handoff bundle still matches its manifest and packaged artifact refs, diagnosing missing, tampered, duplicate, or unreferenced files without importing trust. Operators can first emit a dry-run `<retention-gc-plan-v1 "molten.retention.gc-plan.v1" ...>` that lists requester, policy, authority, supporting-evidence, reference-index, local-retention, remote-GC, remote-clearance, and evidence-only boundary gates without writing retention receipts, tombstones, or deleting content. Applying from a plan uses `<retention-gc-apply-v1 "molten.retention.gc-apply.v1" ...>`: the operator supplies a stored plan ref, Aspen recomputes the plan from its embedded candidate/evidence before mutation, denies on drift or failed admission, and only then emits the normal retention receipt/tombstone refs for unchanged passing plans. `<retention-receipt-v1 "molten.retention.receipt.v1" ...>` denies when pins, legal holds, retained refs, missing requester/policy/authority/supporting evidence, remote uncertainty, or incomplete proof remain; passing destructive actions emit tombstone/redaction evidence through `<retention-tombstone-v1 "molten.retention.tombstone.v1" ...>` without leaking private content. Evidence-ledger GC, chunk-store GC, and evaluation-cache invalidation now take explicit requester, policy, authority, evidence, retained, remote peer, remote ref, reference-index, remote-GC, remote-clearance, reference-index-complete, and non-dry-run apply-ref inputs; they require matching local `<retention-evidence-admission-v1 "molten.retention.evidence-admission.v1" ...>` receipts for apply-mode policy/authority/support/index/remote-plan proofs, require per-remote `<retention-remote-gc-clearance-v1 "molten.retention.remote-gc-clearance.v1" ...>` receipts for every known remote/peer, emit per-candidate `<retention-gc-execute-v1 "molten.retention.gc-execute.v1" ...>` gates that bind subsystem/action/object/class/apply/receipt/tombstone scope, and bind admission summaries plus per-remote/execution diagnostics in subsystem receipts before mutating local state. Operators can emit `<retention-gc-audit-v1 "molten.retention.gc-audit.v1" ...>` from an execution gate ref to inspect the plan → apply → execute → receipt → tombstone chain and its consistency diagnostics; the audit artifact is explanatory evidence only and does not grant authority, policy, resource, provenance, transport, execution, source-gate, remote-GC, or deletion trust. Catalog and MCP read-only discovery classify retention GC plan/apply/execute/audit artifacts by stage, decision, subsystem, object ref, retention class, and chain refs; the `search_retention_gc` MCP tool only returns catalog evidence and never replaces plan/apply/execute/admission gates. Remote clearance can be produced through transport-neutral `<retention-remote-gc-clearance-request-v1 "molten.retention.remote-gc-clearance-request.v1" ...>`, `<retention-remote-gc-clearance-response-v1 "molten.retention.remote-gc-clearance-response.v1" ...>`, and `<retention-remote-gc-clearance-import-v1 "molten.retention.remote-gc-clearance-import.v1" ...>` artifacts; import stores the embedded peer clearance locally only when request, response, peer, remote, object, action, policy, authority, current/revoked state, and retained refs match and pass. `<retention-remote-gc-clearance-live-workflow-v1 "molten.retention.remote-gc-clearance-live-workflow.v1" ...>` binds the request, response, import, and node-control live transport receipt refs for deterministic loopback workflows and operator-managed multi-host request-send/response-send/import-workflow flows, but the local import gate remains the only path that stores usable peer clearance. Secret cleanup requires actual matching retention receipt values for the cleaned secret and tombstone. Denied retention decisions leave content intact. Retention explain artifacts, candidate bundles, bundle profile receipts, bundle verification receipts, retention plans, apply receipts, retention receipts, remote-clearance workflow receipts, and dogfood retention GC release refs are deletion-safety evidence only and do not grant authority, provenance, transport, policy, resource, source-gate, remote-GC, or execution trust.

## Execution adapters

Wasmtime actors are sandboxed actors. They receive narrow hostcalls such as:

- send envelope,
- subscribe/observe,
- blob get,
- blob put.

WASI is deny-by-default. Filesystem, network, clocks, environment, and sockets require explicit capabilities and policy admission. The local harness currently accepts Wasm hostcall actors only with explicit module/WIT/allowed-hostcall fixtures, `wasmparser` validation, import inspection receipts, no ambient/WASI imports, and no-WASI Wasmtime execution receipts for core modules. Modules that export the `molten.wasm.abi.v1` memory/alloc/dealloc ABI receive canonical Preserves actor-input bytes and return canonical Preserves output bytes with input/output refs in the execution receipt. The harness engine enables Cranelift NaN canonicalization, so floating-point NaN results take one bit pattern on every host. Each step admits exactly one call of its own hostcall operation: the hostcall trampoline denies a second call, or a call of another operation, synchronously before recording it or writing a response, and the step fails.

Steel is trusted orchestration and experimentation glue, but only through admitted runtime APIs. The local harness now executes reviewed Steel hostcall actors when explicit source/callable fixtures, source refs, review receipts, and allowed-hostcall contracts validate. Execution uses a raw Steel VM with no prelude, modules, or ambient primitives: scripts are admitted as a closed definition language whose identifiers are confined to their own bindings and a metered primitive table, every lambda entry and primitive spends deterministic fuel, primitive allocation is charged against a memory ceiling, hostcalls are admitted against their limit before dispatch, and the callable is invoked by name rather than spliced into source (see [Steel sandbox and metering](technical/execution/steel-sandbox-and-metering.md)). Each admitted step records a Steel execution receipt with the real remaining fuel.

Ref-backed job execution uses the same content/evidence boundary. `job-ref-submission-v1` names the job id, operation id, executable content ref, input content refs, schema/effect/policy/provenance/evidence refs, handler profile, and authority context without inline large bytes. The deterministic local worker verifies executable and input chunk manifests before running, pins executable/input/output refs while active, emits status/fetch/verify/cleanup evidence, stores result bytes as chunk manifests, and records `job-ref-receipt-v1` in the ledger. These receipts provide replay and delivery evidence only; they do not grant authority, provenance, policy, resource, or transport trust.

## Debugging, tracing, and persistence

Trace records are data, not just logs. Deterministic test and playback depend on trace records being canonical, hashable, and tied to state snapshots.

Aspen should be able to emit canonical Preserves trace records for:

- actor start/stop,
- turns,
- assertions and retractions,
- messages,
- policy decisions,
- choreography transitions,
- Raft proposals/commits/reads,
- receipts and evidence references,
- object/vat state deltas where authorized,
- deterministic scheduler keys, before/after state hashes, effect requests/responses, and replay divergence boundaries.

Every committed turn carries a cause from one closed vocabulary, and the cause is part of the canonical
turn record that the trace binds. The cause names why the turn ran: the prior turn that released the work,
a scope `cleanup`, a linked-task release with its reason, a declared periodic activation, a delay with the
causing turn and the amount that expired, or a bounded `external` description for inputs outside the runtime
model. The cause comes from the transition input and is never derived from a wall clock, so replay reproduces
it exactly. A record with an absent or unknown cause fails validation instead of recording an opaque string,
and a replay whose cause differs compares as divergent.

A trace proves the recorded causal order only. It is not a complete account of what happened, and it carries no
authority.

The replay law is:

```text
same artifacts
+ same dependency closure
+ same initial state
+ same schema refs
+ same policy refs and capability state
+ same handler profile
+ same deterministic seed or recorded effect log
= same canonical trace records, receipts, outputs, and final state hash
```

Replay should stop at the first divergent boundary: scheduler order, input hash, effect request, effect response, policy decision, committed action, receipt, trace, output, or state hash.

Service state is read as a union of derived assertions rather than a single value. Committed lifecycle, system-extension phase, and production readiness state project into one set of `started`, `ready`, `complete`, `failed`, and user-defined values; `ready` implies `started`, a normal one-shot finish reports `complete`, and `up` is derived over `ready` or `complete`. A dependent names the assertion it requires, and a user-defined state satisfies no built-in requirement. The projection is a pure function over committed state: it never drives a lifecycle transition and grants no authority.

SAM service supervision follows the same evidence-first rule. Demand/startup, failure, lifecycle, monitor notification, restart decision, cleanup, retraction, and retention records are canonical Preserves artifacts. A supervision gate receipt replays the report and binds failure/status/lifecycle/restart/monitor/cleanup evidence for operator review, but it is not authority: service names, monitor delivery, and gate receipts cannot replace explicit authority, resource, policy, provenance, or source gates before side effects.

The first-class testing harness makes determinism and replay core invariants: evidence-bearing integration, transcript, property, chaos, dogfood, CI, and admission runs are deterministic by construction, replayed from a recorded effect log, recorded for replay, or explicitly marked non-replayable and excluded from deterministic gates. The harness uses the same Preserves communication rail as the runtime. Harness control commands, actor stimuli, dataspace assertions/retractions, adapter fixtures, effect request/response records, observations, traces, receipts, diagnostics, oracles, and reports cross the harness/runtime boundary as canonical Preserves values or Aspen envelopes. Text, JSON, JUnit, TAP, and markdown reports are rendered views over canonical evidence, not the normative oracle. Preflight guards require explicit harness privileges, hermetic deterministic inputs, versioned schemas, fail-closed evidence, visible fixture mutations, production/test separation, secret/capability hygiene, governed golden updates, bounded resources/logical time, canonical scheduler/liveness outcomes, adapter contract gates, and replay eligibility gates. Additional harness rails cover adapter conformance, cross-actor-kind interoperability for native Rust/Steel/Wasm/adapter-backed/remote-proxy actors, system-layer suites for Synit/SAM-like demand-driven services and supervision, reproducibility bundles, counterexample shrinking, negative/security suites, upgrade replay, boundary coverage, deterministic multi-peer simulation, resource regression, golden traces, and flake prevention.

The Goblins-inspired vat layer adds a long-term goal of time-travel debugging:

```text
snapshot actormap
+ record turn inputs/deltas/policy decisions
+ replay to failure point
+ inspect authority graph subject to debugging capability
```

Persistence must preserve authority graphs. Object snapshots should not be able to claim authority that the object did not already hold.

## Coordination modes

| Problem | Use |
| --- | --- |
| Reactive local routing and service discovery | Dataspace assertions / Observe patterns |
| Fine-grained local object behavior | Vat/object layer |
| Async calls across vats/actors/peers | Far refs + promises/vows |
| Legal multi-party workflow shape | Trellis choreography |
| Strongly consistent replicated control-plane & coordination state | In-tree replicated Raft (`fabric_consistency::raft`, `MultiRaftNodeHost`, `ReplicatedCoordinationBackend` with `Linearizable`/`LocalStale`, `Lease` denied) |
| Single-process coordination and registry state | In-process control registry (`raft_control_plane`, `LocalOnlyCoordinationBackend`), `local-committed` / `local-stale` reads |
| Large immutable content | Content refs + handle-rooted durable `/iroh-bytes/4` (`DurableBlobProtocolHandler`, `LiveMeshTransferAdapter`) |
| Remote message fanout & federated assertions | Aspen-scoped `/iroh-gossip/1` (`FederatedDataspaceShell`, plaintext `PeerData` suppressed) + `molten/mesh-pool/2` |
| Mutable replicated state | Multi-Raft groups, federated dataspace, and world-head rails (`iroh-docs` removed) |
| Static policy/config/schema gates | Nickel contracts |
| Dynamic reviewed predicates | Steel contracts |
| Capability enforcement | Basalt / UCAN |
| Receipts and audit evidence | Cairn + Octet/Valence |
| Tamper-evident evidence continuity | Scoped chain hashing + Trellis predicates |

## Startup source binding, hosting, and pilot adapters

Normal node startup (`node run`, `run-loop`, `serve`) admits the current executable before
layout, restart or lifecycle effects. The loader reads an independently provisioned
`source-gate-trust.json`, authenticates the signed runtime output of the Nix producer
(`molten-nix-source-binding-v2`) with the selected key through an environment-cleared
daemon-store verifier, requires that output's signed Nix closure to be exactly its measured
candidate runtime closure, rehashes every listed store root in bounded batches, re-measures the
retained Octet cohorts, policy and profile, and requires `/proc/self/exe` to equal the bound ELF.
The build attestation (the six candidate and Octet gate build, compiler and runtime graphs)
stays on the approval host, which checks it with `molten source-binding verify-attestation`;
the node records only its `provenance_ref`. Only that path yields the opaque
`ValidatedNodeSourceGate`; `verify_selected_node_output_with_root` checks a selected output
for authoring without granting current-process admission. Source admission grants no group,
port, observer or effect authority. See `docs/node-state-filesystem-authority.md`.

`node service-host` loads an operator-signed native bundle into `node_service_host` and
retains the installed host across the actual long-lived node loop. `node_service_hosting`
owns capability-rooted group, member, work and claim state, ordered intent-before-effect
lifecycle, fenced restart and explicit cross-generation migration. Effects returned by
native callbacks are routed only through an explicitly configured effect runtime.

The opt-in local `node serve --live-iroh --service-host-control-stdio` boundary serializes
bounded commands through that same retained owner while its actual listener remains active.
It does not reopen live host/replica stores or infer operation permission from startup trust.
EOF closes the owned reader, listener and installed runtime without fabricating a successful
listener receipt. Independent current operation grants still precede every protected operation.

Scope-currentness observation is a separately admitted operational read. The scope domain owns
the actual quorum challenge and ledger/term/index validation; the node composition retains only
its narrow observation clients. Returned state/currentness/time data are not the sealed
`CurrentState` used for mutation admission and do not consume its read fence. An operator must
sign the actual observed snapshot, not an invented genesis term or receipt. Protected staging
still rechecks the independent current scope roots, consumes the real read, reserves its durable
fresh probe, verifies the holder grant, and observes an actual committed application transition.
Retained Raft ingress treats only a pre-session idle accept deadline as absence of an
incoming session. It keeps listening without consuming the admitted delivery budget;
session/protocol failures and budget exhaustion remain terminal, not implicit retries.

The installed-consumer checks require closure of the real serving owners before journal readback,
the exact scope state, terminal materialized effect, native completion-bound readiness and the
same durable work completion after source-admitted reopen. Failure cases also start an actual
replacement serving process under the unchanged selected configuration. They require its exact
independent install admission, retained Unknown work and unchanged protected proposal/application
facts; a one-shot status read alone is not replacement-router proof. Execution results belong to
the active change evidence. These checks confer no production or global exactly-once claim.


`test remote session` exposes the receiver-owned recorded session source. Envelope build,
local publication and job workers consult one generation-bound view of initialized sender
and receiver roots; refusals are emitted as canonical denial receipts. A local recording is
not evidence of a remote peer's knowledge.

`reliability` hosts the bounded live register client, checker import, experimental operator
provisioning and the readiness verifier used by OnixOS. `federation` exposes the actual
two-process pull fixture and offline detached verification. `world_witness` binds world-head
finalization to a fresh signed external highest-state query from the separately published
release-channel index provider. `spacewasm` is an optional feature with its own
runtime cohort and is neither default nor production-admitted; the earlier Wasmtime 33
`component-rpc` pilot has been retired and removed from the workspace, succeeded by the
Wasmtime 49 `molten-fabric-wit-rpc-v1` typed RPC dispatcher (`src/wasm_component/witrpc/`).

## Roadmap Cairn changes

Active production-readiness work lives under `.cairn/changes/`. Accepted requirements are recorded under `.cairn/specs/`, and completed architectural slices are preserved under `.cairn/archive/`. Historical `cairn/archive/` records remain retained. The drained/archived roadmap includes:

- `runtime-spine` — canonical envelope, Preserves boundary, adapters, policy/evidence/storage gates.
- `synit-sam-runtime` — dataspace assertions, Observe patterns, turn semantics, service dependency assertions, tracing.
- `goblins-vat-runtime` — vats, transactional actormap, object refs, promises, revocation, safe serialization, debugging.
- `trellis-choreography` — protocol manifests, Trellis projectability/projection, dataspace endpoint interpreter.
- `trellis-raft-consensus` (historical slice name) — Raft control-plane state; implemented in-tree without Trellis as the replicated `fabric_consistency::raft` and the in-process `raft_control_plane` registry.
- `trellis-runtime-predicates` — Trellis-bounded runtime predicate receipts for dataspace assertion visibility, turn commit/rollback, deterministic pattern matching, Observe delivery, and harness/gate replay binding, with follow-up promises, revocation, snapshots, and service dependency admission.
- `unison-artifact-registry` — content-addressed runtime artifacts, names as metadata, dependency graph, semantic docs/transcripts.
- `unison-effect-handlers` — Unison ability-inspired effect/capability manifests with admitted handler profiles for production, local, chaos, and profiling execution.
- `unison-remote-artifact-sync` — Iroh-backed dependency closure sync and remote execution envelopes for admitted artifacts, not arbitrary mobile closures.
- `unison-typed-storage` — schema/type/artifact-bound durable values, typed references, storage handlers, and migration recipe artifacts.
- `unison-upgrade-sessions` — structured, receipt-backed upgrade/refactor sessions for aliases, artifacts, schemas, protocols, policies, and cleanup; protocol-affecting `drain-sessions` tasks must bind passing `protocol-session-gate-receipt-v1` evidence with terminal session-state refs for the old protocol artifact before cutover.
- `unison-schema-identity` — unique vs structural schema identity, compatibility decisions, and schema evidence for storage/protocol/effect boundaries.
- `unison-evaluation-cache` — deterministic validation/projection/test cache keyed by canonical inputs, dependency closures, handler profiles, and policy refs.
- `unison-executable-transcripts` — markdown-like executable docs, examples, and bug repros with canonical trace/receipt expectations.
- `unison-structured-rewrite` — structural find/rewrite over canonical artifacts with preview, validation, receipts, and upgrade-session integration.
- `unison-artifact-catalog-mcp` — catalog/search/rendering and MCP-style introspection tools for artifacts, dependencies, receipts, transcripts, and upgrades.
- `unison-distributed-job-dag` — lazy content-addressed distributed job DAGs with stage artifacts, placement, fusion, memoization, and handler profiles.
- `deterministic-test-playback` — central replay law, deterministic scheduler, logical time/random, record/replay handlers, turn journals, snapshots, and first-divergence diagnostics.
- `first-class-testing-harness` — canonical suite/case/fixture/report artifacts, preflight implementation guards, fresh deterministic local runner, Preserves harness communication rail, canonical oracles, fixture adapters, first-divergence reports, transcript/replay/chaos/property/dogfood integration, adapter conformance, cross-actor-kind interoperability, system-layer suites, repro bundles, security suites, upgrade replay, boundary coverage, deterministic multi-peer simulation, resource regression, golden traces, and flake prevention.
- `admission-evidence-validation` — fail-closed admission evidence validation: mandatory per-step admission decision records, suite-step request binding, policy recomputation, denied-turn rollback checks, denied-effect suppression, policy-decision replay divergence, and gate receipt admission checks.
- `policy-boundary-preflight` — initial explicit policy preflight before side effects: canonical policy snapshots, policy-gate report evidence, static boundary/Basalt context/Steel predicate review checks, and pass-evidence receipt refs.
- `nickel-basalt-policy-preflight` — executable policy preflight evidence: deterministic Nickel source/export normalization, Basalt Nickel contract envelopes, bound Basalt preflight receipts, stale/tampered evidence rejection, and Nickel/Basalt gate receipt refs.
- `capability-context-admission` — capability-bearing admission context: canonical capability fixtures, deny-by-default grants, authority-bound admission decisions, effect authority checks, capability divergence diagnostics, and Basalt/UCAN replacement seam.
- `basalt-ucan-capability-preflight` — executable authority preflight evidence: Basalt authority contract envelopes, bound authority preflight receipts, explicit local UCAN proofset refs, grant-ref binding, stale/tampered evidence rejection, and authority gate receipt refs.
- `mandatory-capability-fixtures` — no implicit authority for evidence-bearing suites: explicit capability fixtures required for execution, validation, gate receipts, examples, and future Basalt/UCAN proof bundles.
- `mandatory-actor-registry-fixtures` — no inferred actors for evidence-bearing suites: explicit actor registries required for execution, validation, gate receipts, examples, and future Steel/Wasm/adapter/remote-proxy executor evidence.
- `mandatory-budget-fixtures` — no default resource policy for evidence-bearing suites: explicit budget fixtures required for execution, validation, gate receipts, examples, and future Nickel/Basalt resource policy refs.
- `nickel-basalt-budget-preflight` — executable resource-policy evidence: deterministic Nickel budget source/export normalization, Basalt resource contract envelopes, bound resource preflight receipts, stale/tampered budget-gate rejection, and budget usage binding checks.
- `sealed-repro-bundles` — portable pass evidence bundles with seal metadata, embedded report gate receipts, report/suite/effect/policy/capability/budget refs, exact receipt recomputation, and diagnostic-only failure bundles.
- `sealed-repro-verify-unpack` — explicit sealed bundle lifecycle: canonical verification receipts, verified unpacking of report/suite/receipts, and fail-closed rejection of failure/unsealed/tampered bundles.
- `sealed-repro-redaction-preflight` — conservative confidentiality rail for portable pass artifacts: redaction policy/gate refs, forbidden sensitive marker scans, and fail-closed rejection of missing/tampered redaction evidence.
- `redacted-repro-export-profiles` / `repro-reveal-encrypted-ref-binding` — explicit `deny-sensitive`, `redacted-diagnostic`, and `encrypted-private` export profiles; deterministic redaction transform manifests/receipts bind source report/suite, policy, profile, output bundle, marker coverage, and loss classification; encrypted-private unpack requires reveal receipts bound to the exact encrypted-ref ids in the bundle; diagnostic/private bundles stay out of pass gates unless future gate-preserving policy explicitly allows them.
- `signed-evidence-receipts` / `signed-receipt-keyring` / `release-promotion-gate` — signed receipt envelopes that bind canonical evidence bytes to signer identity, key purpose, trust roots, expected subject refs, parent receipt chains, release bundle member verification, and the final promotion decision signature; ledger-backed key records and revocation/rotation records make currentness auditable; the promotion gate aggregates bundle verification, current keyring evidence, and source/Octet/Cairn markers into a final evidence-only pass/deny receipt, and promotion summary readback binds the signed final decision into one compact evidence artifact.
- `chain-hashed-evidence-ledger` — scoped canonical hash chains for tamper-evident evidence continuity, turn journals, artifact publication lineages, and local ledger checkpoints (`local-checkpoint` control-plane mode) without introducing a cryptocurrency or global actor-message chain.
- `local-evidence-ledger-store` — local content-addressed evidence ledger for reports, receipts, bundles, indexes, retention pins, import/export receipts, and GC-safe dependencies.
- `executor-hostcall-boundary` — canonical hostcall envelopes, mandatory executor preflight, conformance refs, and negative security tests for native, reviewed Steel, and reviewed Wasm hostcall actors.
- `wasm-preserves-abi` — `molten.wasm.abi.v1` core-module memory ABI for canonical Preserves bytes across Wasmtime actor input, hostcall request/response, and output boundaries.
- `steel-vm-executor` — reviewed Steel VM execution receipts for explicit source/callable fixtures with no ambient authority.
- `adapter-remote-proxy-preflight` — executable adapter and remote-proxy preflight fixtures with manifest/peer/contract/transcript evidence before deterministic gates.
- `iroh-sealed-repro-exchange` — Iroh blob publish/fetch flow for sealed bundles and receipt chains with local verification, ledger import, and confidentiality-preserving reveal boundaries.
- `haskell-runtime-patterns` — Haskell-inspired but non-compatible runtime laws: pure core/effectful shell, capability-style effect handlers, Hegel property laws and shrinking, STM-style transactional turns, adapter law conformance, newtype/phantom-authority discipline, typed protocol state machines, golden canonical traces, parser-combinator-style DSLs, optic-inspired redaction/diffs, and strictness/resource guards.
- `octet-enforcement-gates` — Octet/Valence source/evidence gates for core purity, adapter boundary evidence, authority typing, harness backdoors, production/test separation, secret rendering, resource source shape, fingerprint drift, fail-closed caveats, and review receipt linkage.
- `authority-identity-revocation` — principals, node/actor/service/session ids, UCAN authority contexts, revocation, key rotation, and gatekeeper resolution.
- `resource-governance-backpressure` — resource grants, quotas, deterministic backpressure, Wasmtime/Steel/native budgets, and overload receipts.
- `delivery-idempotency-replay` — operation ids, delivery classes, dedup ledgers, sequence windows, retries, and replay protection.
- `failure-supervision-lifecycle` — lifecycle states, links/monitors, supervisors, restart policy, service assertions, failure rollback, and cleanup.
- `retention-gc-pinning` — retention classes, pin sources, reference indexes, tombstones, redaction hooks, per-remote GC clearance, safe GC eligibility, and catalog/MCP discovery for retention GC audit chains.
- `secrets-redaction-confidentiality` — secret refs, confidential field labels, redaction markers, encrypted refs, reveal receipts, and safe replay/catalog output.
- `supply-chain-provenance-builds` — provenance records, trust states, reproducible build records, Nix derivation evidence refs, build verification receipts, artifact install/remote-sync gates, sensitive-artifact stronger provenance, catalog/MCP summaries, and review/attestation receipts.
- `supply-chain-provenance-ux` — direct CLI diagnostics for canonical provenance records, reviewed fixtures, trust-state evaluation receipts, and read-only summaries without granting authority, policy, resource, transport, execution, or source-gate trust.
- `supply-chain-provenance-admission-binding` — fail-closed binding between `reproducible-verified` provenance records and matching passing build verification receipts, with build record refs and receipt refs captured as provenance evidence only.
- `peer-bootstrap-negotiation` — peer bootstrap inputs, handshake records, feature negotiation, capability offers, resource limits, and join admission.
- `content-addressed-chunk-store` — deterministic chunk manifests/Merkle roots, chunk-level dedup, streaming verification, resumable fetch, range reads, and chunk-aware retention/GC.
- `persistent-node-identity` — stable Iroh/node identity across restarts, drift detection, key-source receipts, and bootstrap/replay integration.
- `operator-receipts-dogfood` — operator confidence rail with local dogfood workflow, durable content-addressed receipt ledger, `molten receipts list/show/validate/export` CLI readback, redaction-safe summaries, and replay/transcript evidence.
- `plugin-host-abi` — versioned host ABI discipline for sandboxed artifacts, lifecycle callbacks, Preserves result encoding, and hostcall/effect mapping.
- `federated-pull-sync` — Aspen-inspired sovereign pull-sync for artifacts, chunks, docs, catalogs, receipts, and app resources with signed verification and local admission.
- `blob-ref-job-submission` — content-ref-only job submissions, deterministic local worker fetch/verify/pin execution, worker status assertions, ledger receipts, and result chunk manifests.
- `coordination-primitives` — strongly consistent control-plane services for locks, fencing tokens, queues, semaphores, rate limits, elections, barriers, and service registry, exposed via dataspace assertions.
- `remote-dataspace-harness-cli` — operator CLI for canonical remote dataspace envelopes, local publish/deliver, two-peer replayable harness runs, and remote gate receipts.
- `molten-node-runtime-daemon` — durable node process with explicit config/state roots, adapter lifecycle, local Preserves control surface, health, shutdown, and startup receipts.
- `node-control-socket-runtime` — file-backed local Preserves control inbox/outbox, queue receipts, and active startup-bound control locks.
- `node-control-operation-dispatch` — side-effecting node control operations for artifact install, node-local job run, and strict source-gate validation with ledger-resolved payloads and fail-closed preflight.
- `node-control-daemon-loop` — bounded local node control loop with deterministic inbox drain order, heartbeat/loop receipts, idempotent duplicate dispatch, and shutdown stop semantics.
- `node-control-shutdown-admission` — pure shutdown admission over request evidence, startup adapter receipts, and active-lock facts; admitted plans close adapters in reverse start order, while denied requests publish diagnostic denial evidence and preserve the active lock, startup evidence, and prior shutdown receipts.
  [Acceptance and bounded review](../.cairn/archive/1970-01-01-fix-node-shutdown-admission/evidence/2026-10-16-acceptance.json)
  distinguish canonical local lifecycle observations from arbitrary external adapter shutdown.
- `node-control-provenance-gates` — canonical provenance records/receipts and node-control install/run preflights that require admitted reviewed/reproducible/policy-trusted provenance before side effects.
- `node-control-iroh-ingress` — deterministic local-Iroh ingress envelopes and receipts that validate peer bootstrap, authority, policy, resource, and scoped delivery idempotency before enqueueing into the durable control inbox.
- `node-control-supervised-runner` — bounded `molten node serve` supervisor around local-Iroh ingress delivery and the durable control loop, with service locks, heartbeat receipts, duplicate-runner denial, and shutdown stop receipts.
- `node-control-live-iroh-transport` — real `iroh-gossip` transport boundary for canonical node-control ingress bytes, live transport receipts, and loopback coverage that feeds the same durable ingress path without granting authority.
- `node-control-live-serve-listener` — bounded `serve --live-iroh` listener mode that publishes its bound ticket once the endpoint is bound, records listener/session/neighbor receipts, accepts live gossip events through the live receive boundary, and drains through the supervised control loop. `node control-history` reads the resulting delivery, pending, and processed history without writing to the state root.
- `node-control-authority-delegation` — canonical node-control authority grants and receipts that make live ingress resolve peer/node/operation/scope/epoch/revocation delegation evidence before enqueue while keeping Iroh transport, bootstrap, policy/resource, and provenance gates separate.
- `node-control-live-peer-tickets` — canonical live endpoint tickets and peer admission receipts that bind live ingress peer bootstrap refs to node/topic/endpoint evidence before enqueue, while preserving separate authority delegation and provenance gates.
- `node-control-supervisor-policy` — canonical supervisor policies and receipts for bounded restart admission/denial, stale service-lock recovery, duplicate-runner denial, heartbeat/restart/shutdown drain bounds, and fail-closed service locking.
- `node-control-live-send-ux` / `node-control-live-send-retry-idempotency` — external `control-ingress-live-send` workflow that uses bound live tickets to join real Iroh gossip topics, publish canonical ingress bytes, guard derived operation ids, retry bounded join/publish failures with receipts, suppress duplicate state-root-bound sends, and record send/transport plus live workflow runbook receipts without treating transport as authority.
- `node-control-live-import-ux` — explicit `live-ticket-import` and `authority-grant-import` commands with canonical import receipts that validate moved ticket/admission/grant artifacts before importing them into another state root while preserving receiver-side bootstrap, authority, policy/resource, and provenance gates.
- `node-control-live-send-diagnostics` — live-send ticket expectation guards, sender-state-root imported peer/grant preflight, deterministic import guidance, and receipt check labels for address support, operation binding, sender evidence, and join/publish success.
- `node-control-live-workflow-bundle-import-export` — canonical live workflow handoff bundles containing ticket, peer admission, authority grant, and supporting receipts, plus import/export receipts that validate bindings while remaining non-authority operational evidence.
- `node-control-live-workflow-bundle-verify` — offline bundle verification receipts for member refs, expected bindings, malformed members, and supporting receipt kinds before sender-state import; verify receipts remain non-authority/non-provenance.
- `node-control-live-workflow-bundle-gate` — operator gate receipts that re-run bundle verification and optionally require a current matching verify receipt before import; gate receipts remain non-authority/non-provenance.
- `node-control-live-workflow-bundle-apply` — gated sender-side apply receipts that revalidate bundles/gates, import ticket/admission/grant members, dry-run live-send preflight by default, and perform live Iroh send only with explicit `--send`; apply receipts remain non-authority/non-provenance.
- `node-control-live-workflow-bundle-reconcile` — receiver evidence reconciliation receipts that bind apply/send refs to receiver ingress, durable queue, and optional control receipts while surfacing missing/wrong/denied receiver outcomes; reconcile receipts remain non-authority/non-provenance.
- `node-control-live-workflow-bundle-ack` — portable ack bundles and import/export receipts that carry reconcile plus receiver evidence back to the sender ledger after ref/operation/request binding checks; ack artifacts remain non-authority/non-provenance.
- `node-control-live-trellis-workflow` — finite Trellis sender/receiver workflow gating for live bundle handoff, apply evidence, and ack/reconcile evidence via replay-bound `protocol-session-gate-receipt-v1` receipts; protocol gates remain evidence only and do not replace peer bootstrap, authority, policy/resource, provenance, or transport checks.
- `sam-service-supervision-runtime` — demand-driven SAM services with readiness/failure assertions, logical supervision, restart policy, resource bounds, cleanup receipts, and replay-bound supervision gate receipts.
- `trellis-protocol-session-runtime` — Trellis-gated protocol manifests, endpoint projection, protocol-message envelopes, session state, dataspace-backed interpreters, and replay-bound protocol session gate receipts.
- `raft-control-plane-registry` — single-process control registry for protocol/artifact/policy/capability pointers and receipt indexes, with `local-committed` reads authoritative only inside that process.
- `job-dag-iroh-worker-execution` — remote-shaped job worker requests/results over remote dataspace/Iroh using target sync, admission, execution receipts, and recorded replay logs.
- `job-dag-iroh-worker-cli-ux` — operator CLI for worker request generation, recorded local-gossip worker execution, worker evidence directories, ledger import, and read-only worker receipt summaries.
- `job-worker-coordination-scheduling-ux` — coordination queue/claim/lease wrapper for job workers with duplicate operation replay, fencing-token stale denial before execution, schedule receipts, and ledger-visible status UX.
- `dataspace-delivery-idempotency` — scoped operation ids, dedup windows, retry receipts, and replay protection for remote/local dataspace, services, protocols, and job workers.
- `delivery-idempotency-ux` — direct CLI diagnostics for canonical delivery scope refs, operation ids, idempotency checks, stored receipt lookup, and duplicate-suppression evidence without granting transport, authority, provenance, policy, resource, or execution trust.
- `secrets-redaction-encrypted-refs` — usable confidentiality rail with secret refs, redaction markers, encrypted refs, reveal/decrypt receipts, and commitment-based replay.
- `plugin-host-lifecycle-runtime` — artifact-backed plugin install/permission/lifecycle/hostcall/health/upgrade receipts over existing executor/effect boundaries.
- `system-extension-service-runtime` — distinct executable system-tier manifests, generation-fenced callbacks, exact typed fabric effects, bounded supervision, checkpoint recovery, upgrade/rollback, readiness, and operator evidence without widening ordinary plugin authority.
- `coordination-services-control-plane` — coordination services for locks/fencing, queues, semaphores, rate limits, elections, barriers, and service registry assertions on the in-process control registry.
- `coordination-control-plane-ux` — operator CLI for canonical coordination manifests, requests, batch apply reports, read-only summaries, and duplicate operation-id replay evidence.
- `operator-dogfood-node-workflow` — end-to-end local node dogfood workflow with canonical checkpoints, reports, repro bundles, and release gate receipts.
- `operator-dogfood-retention-gc-workflow` — local dogfood release evidence for retention GC plan/apply/execute/audit, candidate bundle verify, and read-only catalog/MCP discovery while keeping retention artifacts evidence-only.
- `operator-dogfood-nix-release-check` / `operator-dogfood-release-evidence-bundle` — Nix release check that depends on hermetic nextest, runs `molten dogfood local-node`, preserves report/gate artifacts, emits verified Nix dogfood evidence, exports/verifies a canonical release evidence bundle, signs and summarizes the promotion receipt, and now emits a deterministic `release-evidence.tar.zst` export plus manifest/verify receipts binding the portable evidence member refs as evidence-only review outputs.
- `admit-continuity-and-workspace-fabric-ports` — default-off optional `onix.mesh.*` Continuity & Workspace fabric ports (`onix.mesh.continuity.dataspace.v1`, `onix.mesh.drop.v1`, `onix.mesh.lease.v1`, `onix.mesh.lens.v1`) over `IrohPeerMesh` (`molten/mesh-pool/2`), workload-neutral Continuity Synit/SAM dataspace namespaces with lease-bound convergent retraction (`crates/molten-dataspace-core/src/continuity/`), WorldCommit/Prolly Mantle CAS GC-root retention holds (`crates/molten-retention-core/src/continuity_holds/`, `crates/molten-node-host/src/zero_trust/continuity_gc_holds/mod.rs`), and `<100 ms` priority revocation propagation over `molten/observe/1` (`crates/molten-fabric-transport/src/revocation_lane/mod.rs`); cross-repo consumers (`onix-mesh`, `tile`, `rats`, `rex-android`, `onix-darwin`) opt in via host policy without placing UI or Wayland semantics in Aspen core. See [Aspen distributed-system fabric boundary](distributed-system-fabric.md).
- `harden-aspen-fabric-zero-trust-and-threshold-recovery` — kernel-authenticated local `AF_UNIX` `SO_PEERCRED`/`SO_PEERPIDFD` transport (`crates/molten-core/src/fabric_transport/local_unix_peercred/mod.rs`, `crates/molten-node-host/src/zero_trust/unix_peercred/mod.rs`, `crates/molten-fabric-transport/src/unix_peercred/mod.rs`), `<= 15m` hardware-attested ephemeral leases + `<100 ms` priority revocation on `molten/observe/1`, fat `x86_64`+`aarch64` `.npkg v3` hybrid PQ mesh session gating (`X25519 + ML-KEM-1024 + ML-DSA-87 + LMS/HSS`, `NoStdLeanKernel` `NLD1` replay, `.unpkg` rejection), `2-of-4` FROST/Shamir threshold root custody anchored on iPhone Apple Secure Enclave + Face ID (`onix-darwin` / `onix-mesh-ffi`) + Mac Pro Secure Enclave + physical FIDO2/YubiKey + offline metal/paper recovery shard (plus optional Android/Pixel Fold StrongBox), zero-network/zero-Raft Break-Glass Local Recovery (`crates/molten-vault-shell/src/break_glass/mod.rs`, `crates/molten-node-host/src/zero_trust/break_glass_host/mod.rs`), two-phase `Audit -> Enforce` host rollout controller (`crates/molten-node-host/src/zero_trust/rollout_controller/mod.rs`), and continuous read-only eBPF auto-containment + compile-time non-overridable `PROTECTED_RESCUE_ALLOWLIST` + redacted `ReplayComplete` forensic capsules pinned in `molten-retention-core` (`crates/molten-node-host/src/zero_trust/ebpf_containment_host/mod.rs`, `crates/molten-world-replay/src/forensic_capsule/mod.rs`), with explicit non-claims for cross-repo `OnixResearch/noble-lang` `.npkg v3` lowering/proving, `onix-darwin`, and `onix-modules` boundaries. See [Aspen distributed-system fabric boundary](distributed-system-fabric.md).

Implementation should proceed as vertical slices. The current first slice has a pure in-process runtime kernel, the `no_std` `molten-dataspace-core` crate behind the `src/engine/` shell, with canonical Preserves runtime values, deterministic dataspace sets for messages/assertions/observers, minimal begin/commit/rollback turn boundaries, and a pure admission gate model (the capability and deny-rule policy in the `no_std` `molten-runtime-admission-core` crate, instantiated over `RuntimeValue` in the dataspace kernel's `admission` module and re-exported from `src/engine/admission/`). The harness drives that kernel for fresh local native actors, records canonical policy-gate/capability-gate/budget-gate/admission-decision/trace/effect/report evidence, rolls denied turns back before commit, suppresses denied ambient effects, and preserves compatibility with the original string-shaped payload shorthand while accepting arbitrary Preserves values for message bodies and exact-value observe/assert/retract payloads. Evidence-bearing execution now requires explicit `<budget-v1 ...>`, `<actor-registry-v1 ...>`, and `<capabilities-v1 ...>` fixtures: omitted budgets/registries/capabilities remain parseable for migration/diagnostics but cannot execute or satisfy pass-evidence gates. Actor registries bind ids to executor kinds, reject inferred actors, and fail closed for unsupported Steel/Wasm/adapter/remote-proxy kinds rather than falling back to native execution. Admission composes static policy with the explicit capability context: capability fixtures deny by default when no grant matches, and admission decision events carry authority evidence bound to the capability context and matching grant/ref or denial. Report validation now fails closed on default resource policy, inferred actor registries, missing/duplicate/tampered admission evidence, missing/stale/tampered executor hostcall boundary evidence, missing/stale/tampered Nickel/Basalt policy preflight evidence, missing/stale/tampered Basalt/UCAN capability preflight evidence, missing/stale/tampered Nickel/Basalt resource preflight evidence, capability authority mismatches, committed actions after denial, and effect records after denied effects. Native harness actors now emit canonical `<executor-preflight-v1 ...>` evidence plus `<actor-input-v1 ...>`, `<hostcall-request-v1 ...>`, `<hostcall-decision-v1 ...>`, and `<actor-output-v1 ...>` envelopes that bind actor id, step/turn, policy ref, capability ref, budget ref, admission evidence, allowed hostcalls, sandbox refs, and runtime trace refs. Reviewed Steel hostcall actors may now declare `<steel-executor-v1 ...>` fixtures that produce bound `<steel-review-receipt-v1 ...>` source/callable/allowed-hostcall evidence and execute in a reviewed Steel VM with `<steel-execution-receipt-v1 ...>` input/output evidence; Steel sources containing forbidden ambient IO tokens or undeclared hostcall use fail closed before side effects. Reviewed Wasm hostcall actors may declare `<wasm-executor-v1 ...>` fixtures that produce bound `<wasm-inspection-receipt-v1 ...>` module/import/WIT/allowed-hostcall evidence; invalid modules, ambient/WASI imports, missing fixtures, undeclared hostcall use, missing operation exports, or mismatched Wasmtime hostcall execution fail closed before side effects. Admitted core Wasm steps instantiate with no WASI, deterministic fuel/memory limits, canonical `<wasm-execution-receipt-v1 ...>` evidence, and `molten.wasm.abi.v1` Preserves byte input/output refs when exported. Executor preflights also bind conformance suite refs for the allowed hostcall profile, with native/Steel/Wasm cross-kind tests over identical Preserves inputs. Adapter and remote-proxy actors can run only with explicit executable preflight fixtures and deterministic/verified transcript profiles; missing fixtures remain fail-closed. Pass-evidence gate receipts include explicit-budget/no-default-resource-policy/resource-policy preflight/Nickel resource export/Basalt resource receipt/budget usage binding, actor-registry/no-inferred-actors/executor-boundary/executor-conformance/Wasm-execution/executor-hostcall-boundary, policy-preflight, Nickel policy source/export normalization, Basalt policy gate/preflight receipt binding, Steel predicate review, capability context/grants/Basalt authority receipt/UCAN proofset/grant-ref binding, hostcall admission/replay, admission, and deterministic replay checks. Report repro exports are sealed pass artifacts: `refs.preserves` embeds a report gate receipt, seal metadata, and refs for report/suite/effect/policy/capability/budget evidence; bundle gates recompute the report receipt exactly before emitting a new `repro-bundle` receipt. `molten test repro verify` emits canonical verification receipts, and `molten test repro unpack` materializes only verified sealed bundles. Sealed bundle export and verification now include redaction policy/gate evidence and reject sensitive Preserves marker records until explicit redaction/encryption support exists. Failure repro bundles remain diagnostic-only.
