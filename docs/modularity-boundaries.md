# Aspen modularity boundary inventory

<a id="molten-modularity-boundary-inventory"></a>

This inventory records the modularity slices that are in place, as evidence for the active Cairn modularity changes. It is intentionally scoped: it defines ownership, pure cores, shell responsibilities, and focused checks without claiming full crate extraction or whole-system correctness.

## Core and dependency classes

`crates/molten-core/` holds in-memory decision cores, transitions, typed identities, and plans. It performs no filesystem, process, network, or clock access and links no execution or backend runtime. It is not dependency-free. Its [manifest](../crates/molten-core/Cargo.toml) declares these external dependencies:

| Dependency | Source |
| --- | --- |
| `blake3`, `serde` | crates.io |
| `artifact-auth-core`, `artifact-binding-core` | Git, `OnixResearch/onix-artifact` |
| `basalt` | Git, `OnixResearch/basalt` |
| `choregraph-history` | Git, `OnixResearch/choregraph` |
| `kamacite-core` | Git, `OnixResearch/kamacite` |
| `content-identity-core`, `schema-migration-core`, `transactional-reconciliation-core` | Git, three `seed.radicle.garden` repositories |
| `executable-extent-core` (optional, `executable-extents` feature) | Git, `seed.radicle.garden` |

Every Git dependency is pinned to a reviewed revision. `cargo test -p molten-core` validates the crate. The root crate depends on it and re-exports it through `molten::core_api` and `molten::prelude`.

<a id="molten-core-no-std-scope"></a>

r[impl molten.project.molten_core_no_std] `molten-core` is `#![no_std]` + `alloc` whenever its default `std` feature is off (`#![cfg_attr(not(any(feature = "std", test)), no_std)]`). In that build, `src/lib.rs` replaces the standard prelude with `core`'s prelude plus the `alloc` items that the standard prelude would otherwise provide (`Vec`, `String`, `Box`, `ToString`, `ToOwned`, `format!`, `vec!`), through a crate-private `#[prelude_import]`. As a result, module sources look the same under both profiles and need no per-file imports that would trip Tigerstyle's `non_trait_imports` lint. Other items are named through `alloc` (collections, `alloc::string`, `alloc::vec`) or `core` (`fmt`, `cmp`, `mem`, `net`, `hint`, `error`, `iter`, `slice`, `str`, `ops`), never through `std`. `blake3` and `serde` are declared with `default-features = false` (`serde` keeps `alloc` and `derive`); the `std` feature turns their `std` features back on. Exactly three modules need the `std` feature, because their upstream dependencies still require the standard library:

| `std`-gated module | Upstream dependency |
| --- | --- |
| `live_binding` | `kamacite-core` |
| `world_merge` (migration identity via `kamacite_core::encode_typed_preserves`) | `kamacite-core` |
| `world_branch_authority` | `basalt` |

Every other module, including `executable_extent` behind `executable-extents`, compiles under `no_std`. `std` is a default feature so the root crate, `molten-release-policy`, and the focused Octet workspaces keep their current API; a consumer that wants only the pure cores (`molten-node-host`, `molten-executable-extent`, and the `no_std` kernels) depends on `molten-core` with `default-features = false`. Crates that mount `molten-core` module sources directly (the `checks/*-octet` roots and `pilots/orchestration/adapters`) declare `extern crate alloc;` whenever a mounted module names an `alloc::` path. Unit tests always link the standard library, so test modules may still use `std`, and the same tests run under both feature profiles.

r[impl molten.testing.molten_core_no_std_ci_gate] The `molten-core-no-std` flake check builds `molten-core` from its own unit graph (`molten-core-no-std-build-plan.json`, generated with `unit2nix -p molten-core --no-default-features --features executable-extents`) and checks, at evaluation time, that the plan enables no `std` feature on `molten-core` or on any crate linked into it and does not contain `basalt` or `kamacite-core`. The check then:

- **Plan freshness.** It runs the pinned `unit2nix` with the same flags in a copy of the source and requires "Build plan is up to date". That message appears only when the recorded `inputsHash` matches the current fingerprint (CLI flags, `Cargo.lock`, and every `Cargo.toml` in the tree). No cargo is available inside the check, so a stale plan fails, and the plan must be regenerated after any manifest change. As a negative, it flips `serde` back to its default (`std`) features in a copy of `crates/molten-core/Cargo.toml` and requires the freshness test to fail.
- **Source guard.** It runs `scripts/check-molten-core-no-std-sources.sh`. The guard rejects any `extern crate` except `extern crate alloc;` in `lib.rs`. It also rejects any `std` path or `use std` outside the `std`-gated modules and test files (`tests.rs`, `**/tests/**`), including imports hidden behind `#[cfg(feature = "std")]`. Compilation alone misses an explicit `extern crate std;` in some module, because the library still builds. So the check plants `extern crate std; use std::fs::read;` in `planning.rs` and a feature-gated `use ::std::time::SystemTime;` in `codec.rs`, and requires the guard to reject both.
- **Compilation.** It compiles the library with `--no-default-features` and with `--no-default-features --features executable-extents`, and runs the unit tests for the no_std feature set.
- **Compile probes.** It appends `use std::fs::read;`, `use std::time::SystemTime;`, and `use std::env::var;` in turn to `src/codec.rs`. Each of those builds must fail with rustc's unresolved-`std` diagnostic for that file.

The `molten-core-tests` flake check runs the unit tests under the default `std` feature set. Compiling under `no_std` rules out ambient OS input/output at compile time. It does not prove that the logic is correct, it does not replace runtime authority gates, and it says nothing about embedded hardware targets.

Cargo dependency classes for the current root crate:

| Class | Dependencies | Boundary rule |
| --- | --- | --- |
| Core | `molten-core`, the [`no_std` kernel crates](#no-std-kernel-crates) other than `molten-preserves-core`, `blake3` for identity-only helpers | Pure functions over in-memory values; no filesystem, process, network, clock, Redb, Wasmtime, Steel execution, Nickel runtime, Iroh, or CLI shells. |
| Codec | `molten-preserves-core` (no_std canonical packed encoding, strict decoding, identity, traversal), `molten-preserves-shell` (`std` text syntax, canonical codec rail, `preserves::IOValue` interop), `preserves`, `preserves-schema`, `serde`, `serde_json`, `toml`, `zstd`, `tar` | Encodes, parses, and hashes canonical artifacts; shared codec helpers must not import high-level domain modules. The canonical byte law is owned by `molten-preserves-core`; `preserves` supplies text syntax and `IOValue` interop through the `crates/molten-preserves-shell/` crate. |
| Policy/evidence | `basalt`, `cairn`, `octet`, `trellis`, `nickel-lang` as authoring or evidence inputs | Constructs and verifies evidence-only values; does not grant authority or runtime trust by itself. |
| Runtime | `syndicate`, `tokio`, `n0-future`, `tracing` | Produces deterministic state transitions and planned effects after admission; shells execute effects. |
| Adapter | `iroh`, `iroh-blobs`, `iroh-gossip`, `redb`, `wasmtime`, `wasmtime-wasi`, `wit-bindgen`, `wasmparser`, `steel-core` | Owns filesystem, transport, store, executor, and hostcall mechanics. Adapter availability is never trust. |
| CLI | `clap` | Parses flags and paths, reads/writes files, renders output, and exits. |
| Test/integration | `hegeltest`, `wat`, Nix VM checks, dogfood checks | Produces evidence for selected fixtures and integration profiles only. |

Dependency-direction rules are authored as Nickel data in `docs/dependency-boundary-policy/valid.ncl`; negative fixtures cover duplicate rules, invalid layers, and empty allow/deny targets. That file is policy data only: no Rust code consumes it, and it does not by itself block an import. Import direction is enforced by the ast-grep [runtime-authority audits](ast-grep-runtime-authority-audits.md) and the Octet source gate. An earlier `molten_core::dependency` import-fact validator had no production caller and was removed.

## No_std kernel crates

<a id="no-std-kernel-crates"></a>

r[impl molten.project.tier1_no_std_kernel_crates] Seventeen kernel crates under `crates/` hold pure cores that used to live in the root crate. Each is `#![cfg_attr(not(test), no_std)]` with `extern crate alloc;`, has no `std` feature, and is built from standard module files with no `parts/**/body.rs` `include!` shards. Unit tests link the standard library and use `hegeltest` for bounded Hegel properties. Every kernel is a workspace member through the `crates/molten-*` member glob, is in `[workspace.metadata.octet]`, so `cargo octet check` covers it, and runs under the `no-std-kernels` nextest profile. The kernels never import the root crate. `molten-raft-core` and `molten-capability-authority-core` depend on `molten-core` without default features. `molten-preserves-core` owns the canonical packed Preserves law, and the ten kernels extracted after it build on it: their records are its `PackedValue`s and their identities are BLAKE3 over its canonical bytes. The root crate keeps the `std` shell for each kernel at the old facade path. Callers of the first six kernels did not change. The ten later kernels changed some public root types, mainly `.value` fields that now carry `PackedValue` and identity methods that no longer return `Result`, and the callers that had to follow. The extraction tasks of [`extract-no-std-dataspace-authority-and-protocol-kernels`](../.cairn/archive/2026-11-29-extract-no-std-dataspace-authority-and-protocol-kernels/tasks.md) and [`extract-no-std-retention-evidence-job-and-catalog-kernels`](../.cairn/archive/2026-11-29-extract-no-std-retention-evidence-job-and-catalog-kernels/tasks.md) list each changed signature and caller.

| Kernel | Owns | Linked dependencies |
| --- | --- | --- |
| `molten-raft-core` | Replicated Raft: replica model (`model`), the transition function for election, client requests, replication, read index, snapshots, rejoin and recovery repair (`transition`), envelope shape validation (`transition::wire`), start admission (`admission`), runtime port identity checks (`ports`), the canonical identity port (`identity`), and typed refusals (`denial`) | `molten-core` without default features, for `consensus_recovery`; the allowlist is that crate's `no_std` closure |
| `molten-fastpath-core` | Fast-path design model: conflict contract (`commute`), profile and quorums (`envelope`), fault corpus (`hazard`), stable-view admission and the application ledger (`quorate`), view-change recovery (`succession`), evidence (`witness`), and the crate-root `Rejection` | none |
| `molten-reliability-model-core` | Register workload profile admission (`profile`), operation plan generation and validation (`generator`), public history projection and audit (`history`), fault-profile timing and partition validation (`fault`), bounded serde text deserializers and closed-vocabulary choices (`mechanism`) | `serde` without default features (`alloc`, `derive`) |
| `molten-wasm-policy-core` | Component model and classified `Denial`, profile cohort validation (`admit_export`), execution planning, materialization `Admission` facts, and the performance profile and optimization policy | `blake3` without default features, `serde` without default features (`alloc`, `derive`); no `wasmtime` or `wasmparser` |
| `molten-composition-core` | Composition scenario, variant and fact vocabulary (`vocabulary`), property evaluation (`judgment`), and the saturation slice contract (`quantum`) | none |
| `molten-runtime-admission-core` | Runtime ingress policy (`ingress`): deny rules, capability grants and the allow/deny decision, generic over the runtime value | none |
| `molten-preserves-core` | Canonical packed Preserves: the `PackedValue` model (`model`), the canonical encoder (`writer`), the strict bounded decoder and its classified `StrictDecodeError` (`reader`), the allocation-free shape preflight (`bounds`), lowercase `blake3:` content references and domain-separated hashing (`identity`), bounded structural traversal (`inspect`), schema ids (`schema`), record builders and readers (`build`, `view`), deny-before-grow collection bounds (`bounded`), and the kernel error convention (`fault`) | `blake3` without default features |
| `molten-capability-authority-core` | Capability tokens and UCAN verification receipts (`credential::tokens`), claim selectors, claim admission and claim use (`credential::claim`), authority identity, grant currentness, admission, gatekeeper live refs and revocation cleanup (`delegation`), effect manifests, handler bindings, effect handles and their attenuation (`actions`), the shared field builders and readers (`wire`), and the typed `denial::AuthorityError` | `molten-preserves-core`; `molten-core` without default features, for the nominal reference domains, so the allowlist adds that crate's `no_std` closure |
| `molten-protocol-session-core` | Protocol manifests and the registries that number their roles, labels and payloads (`manifest`), the choreography lowering and its `Projector` port (`choreography`), sessions, messages, operation receipts, the endpoint transition, the lifecycle gate and typed-facade receipts (`conversation`), admission rules for names, identifiers, refs and bounds (`rules`), the sans-I/O transition core (`sansio`), and the typed `denial::ProtocolError` | `molten-preserves-core` |
| `molten-dataspace-core` | `RuntimeValue` (`value`), turn steps, staged actions, committed records, events and causes (`turn`), the dataspace state machine: turn commit and rollback, facets, recorded clock and random effects, snapshot restore and strict decode, service demand and local routing (`dataspace`), bounded predicates with canonical receipts (`predicates`), envelopes and their actor, capability and evidence wrappers (`envelope`), contract selection, Basalt UCAN authority receipts and policy gates (`spine`), capability admission bound to `RuntimeValue` (`admission`), and the typed `error::DataspaceError` and `boundary` denials | `molten-preserves-core`, `molten-runtime-admission-core`, `serde` without default features (`alloc`, `derive`) |
| `molten-service-fsm-core` | Service manifests, demands, statuses, supervisors, links, monitors, restart policies and receipts (`service_records`), the worker runtime over the dataspace kernel's `RuntimeState` with its suite, report and replay records (`service_runtime`), supervision with restart budgets, owned-state cleanup, report, replay and gate receipt (`service_supervision`), the node service state machine (`node_service_fsm`), the pure node config and adapter-binding builders (`node_runtime`), node profile resolution (`node_profile_config`), lifecycle states, transitions, receipts, trace events, turn failures, scope cleanup and supervisor decisions (`lifecycle`), and the typed `error::ServiceFsmError` | `molten-dataspace-core` and `molten-preserves-core`, plus the dataspace kernel's `molten-runtime-admission-core` and `serde` |
| `molten-coordination-core` | The coordination vocabulary (services, operations, read-consistency modes and bounds), the committed state of locks, queues, semaphores, rate limits, elections, barriers and the service registry, primitive transitions, fencing tokens, receipts and reports, the single-process control registry (`registry`), and coordination time: clock samples, the `time::CoordinationClockPort` a runtime samples once per admitted mutation, sample admission, lease expiry and the re-anchoring core of a basis change; the typed `error::CoordinationError` | `molten-preserves-core` |
| `molten-retention-core` | The retention vocabulary (`vocab`), every canonical retention artifact (class profiles, pins, reference indexes, evidence admissions, remote GC clearances and their live workflow, GC plans and gates, applies, execution gates, audits, lifecycle, receipts with their boundary frame, tombstones, candidate explanations, bundles, disclosure profiles, redaction, verification and summaries), every admission and gate decision over them, the `port::Store` read port, and the typed `failure::KernelError` and `failure::PortError` | `molten-preserves-core` |
| `molten-evidence-proof-core` | Hash-chain evidence: links, the chain index, append, verification, anchors, checkpoints and fork evidence over the `chain::store::ChainArtifactStore` port (`chain`); signed receipts and keyrings (`signed`); artifact provenance and build verification (`provenance`); requirement traceability with aggregate and layered composition (`traceability`); testing-hardening receipts (`hardening`); deterministic drift comparison (`drift`); state-machine proof traces over the `prooftrace::StepReceiptVerifier` port (`prooftrace`); and the typed `error::EvidenceError` | `molten-preserves-core` |
| `molten-resources-core` | Grants with consumption and backpressure receipts (`grants`), runtime limit admission against compiled hard caps (`budgets`), declarative records and deletion gates (`records`), the ordered admission chain and status-subresource isolation (`intake`), watch cursors and informer consistency (`informers`), placement fit and taint/toleration matching (`scheduling`), the reconcile planner and work queue (`controllers`), and the typed `refusal::ResourceError` | `molten-preserves-core` |
| `molten-job-dag-core` | The canonical job DAG with its builders, parsers, routing checks and ambient-token scan (`graph`), deterministic topological planning over the `ordering::DependencyOracle` port (`ordering`), planning, profile and fusion-preview records (`estimates`), job requests (`intake`), receipts and outcome records (`outcomes`), worker delegation and schedule-replay records (`delegation`), remote-execution closure planning and admission (`offload`), count bounds (`limits`), and the typed `denial::JobDagError` | `molten-preserves-core` |
| `molten-catalog-upgrades-core` | Catalog query, result, receipt, summary, view and short-id values, filter matching and classification labels (`catalog`); upgrade plans, tasks, receipts, name pointers and compatibility windows, with the strict Octet source-gate binding behind the `SourceGatePort` (`upgrades`); plugin manifests, admission and lifecycle receipts (`plugin`); secret policy, redaction, encrypted references and markers (`secrets`); peer bootstrap negotiation, sessions, handoff, promotion and subscriptions (`peer`); and the typed `failure::KernelError` | `molten-preserves-core`, `molten-evidence-proof-core`, `molten-protocol-session-core` and `molten-retention-core`, whose parsers the catalog, upgrade and secret kernels call directly |

Shells and error boundaries:

- **`molten-raft-core`.** `src/fabric_consistency/raft/` keeps the Tokio timers, Iroh transport, Redb durability, the async effect traits and executor, and the live services, because effect results carry classified I/O failures. Canonical identities (election timers, snapshots, recovery barriers, entries, recovery corpora) enter the kernel through the `identity::ReplicaIdentity` port. `raft/kernel.rs` binds it to `CanonicalReplicaIdentity`, which hashes the canonical packed Preserves records with BLAKE3. `replica_failure` in the same file maps each `ReplicaError` by its `ReplicaErrorClass`: `Invalid` becomes `Failure::InvalidHarness`, `MalformedObservation` becomes `Failure::Classified` with `FailureClass::MalformedObservation`, and `Encoding` (an identity-port error) becomes `Failure::Preserves`. The text is the same as before the extraction. `apply_replica_event`, `validate_retention_bounds` and the wire codecs keep their `crate::error::Result` signatures.
- **`molten-fastpath-core`.** `src/fabric_consistency/fastpath/mod.rs` re-exports the model at `fabric_consistency::fastpath`. Its `failure` function maps every `Rejection` (conflict contract, fault scenario, ledger, profile, recovery) to `Failure::Classified` with `FailureClass::MalformedObservation`, and keeps the typed reason in the message. The Quint replay harness sends its ledger rejection through the same function.
- **`molten-reliability-model-core`.** `src/live_reliability/model/` binds two ports: `profile::admit` gets the canonical Preserves reference of the profile, and `history::validate` gets the `serde_json` publication size. The profile DTOs in `src/live_reliability/service/profiles.rs` stay in the shell, because they convert into `molten-core` fabric types and hash definitions over canonical Preserves. File I/O stays in `src/live_reliability/` and the CLI. The kernel returns typed issues (`profile::Issue`, `generator::PlanIssue`, `history::Issue`, `fault::Issue`, `mechanism::VocabularyIssue`). Shell callers map them to `Failure::InvalidHarness` with the issue in the message (`profile-denied:`, `plan-denied:`, `evidence-denied:`, `invalid registry workload:`). Evidence import maps them to its own import issues instead.
- **`molten-wasm-policy-core`.** `src/wasm_component/` keeps byte inspection with `wasmparser` (`admission/inspection.rs`) and embeds and decodes the generated Nickel exports. `admission::plan_execution` supplies the declared import surface as a port, because the manifest identity is canonical Preserves. `src/wasm/performance/policy/` decodes the embedded performance profile and supplies the supported component profile to `validate_conformance`. The kernel owns the Wasm domain's own error types: the component `Denial` with its `DenialClass`, and the performance `Denial`. The shell re-exports both unchanged, so no `Failure` conversion happens at this boundary. A component profile that fails to decode becomes `DenialClass::ProfileDenial`, and a performance profile that fails to decode becomes a performance `Denial`.
- **`molten-composition-core`.** `src/harness/composition/` keeps the scenario drivers. They run the `molten-core` system-extension, fabric-time and fabric-durability cores, the Wasm `SliceLedger`, and Preserves checkpoint hashing. The kernel has no error path: `evaluate_properties` returns `PropertyOutcome` values that say whether each property holds. Driver denials become `Failure::InvalidHarness` in the shell, as before.
- **`molten-runtime-admission-core`.** The dataspace kernel's `admission` module (`crates/molten-dataspace-core/src/ingress.rs`) instantiates the policy with the canonical `RuntimeValue` and implements `AdmissionStep` for `RuntimeStep`; `crates/molten-engine-shell/src/admission/mod.rs` re-exports it at the old path. The kernel returns an `AdmissionDecision` (`Allow` or `Deny` with a reason), not an error, and the harness records it as admission-decision evidence. `crates/molten-authority-shell/src/nominal.rs` (re-exported as `molten::delegation::nominal`) and `molten_core::nominal` preserve the nominal admission facades; the Octet nominal-domain catalog and `checks.nominal-reference-domains` pin `crates/molten-core/src/nominal.rs`.

The eleven kernels on `molten-preserves-core` follow its error convention (`molten_preserves_core::fault`). Each returns its own typed error that implements `Classified`, which names the shell class (`InvalidHarness` or `Preserves`), and whose `Display` is the shell's pre-extraction message. `Failure::from_kernel` in `crates/molten-node-host/src/error/convert.rs` maps such an error back with its class and text unchanged. The kernels reach it by two routes:

- **`From` impls in `molten-node-host`.** `convert.rs` holds `From<…> for Failure` for the dataspace kernel's `DataspaceError`, the retention kernel's `KernelError` and `PortError<Failure>`, and the catalog-upgrades kernel's `KernelError`, beside the `ViewError` and `BoundError` conversions of `molten-preserves-core`. Unchanged shell callers keep `?` on re-exported kernel functions. `molten-node-host` therefore depends on `molten-dataspace-core`, `molten-retention-core` and `molten-catalog-upgrades-core`.
- **`Failure::from_kernel` at the root edge.** The capability-authority, protocol-session, service-FSM, coordination, evidence-proof, resources and job-DAG shells call `Failure::from_kernel` themselves, usually through one named helper per shell. `molten-node-host` does not depend on these kernels.

Both routes produce the same `Failure`. The difference between them is a recorded review note, not a difference in behavior; moving the three `From` kernels to explicit `from_kernel` calls would touch every `?` site in their shells.

- **`molten-preserves-core`.** The `molten-preserves-shell` rail (`crates/molten-preserves-shell/`, re-exported as `molten::codec`) keeps text syntax and `preserves::IOValue` interop, and converts with `packed_from_iovalue` and `iovalue_from_packed` at every shell boundary of the kernels below. Strict decoding reports a `reader::failure::StrictDecodeError`: malformed input is `Preserves`, and non-canonical or over-limit input is `InvalidHarness`. The rail's `strict_decode_failure` (`crates/molten-preserves-shell/src/encoding.rs`) and the dataspace kernel's snapshot decode share that classification.
- **`molten-capability-authority-core`.** `crates/molten-authority-shell/`, `crates/molten-capabilities-shell/` and `crates/molten-actions/` keep their `IOValue` signatures and convert with `preserves_rail` and `try_map_value`. `RuntimeAssertion` and its `IOValue` authority read stay in `molten-authority-shell`. `authority_kernel_failure` in `crates/molten-actions/src/types.rs` (re-exported in `crates/molten-authority-shell/src/lib.rs`) sends every `AuthorityError` through `Failure::from_kernel`; every variant is an invalid-harness denial. `molten-authority-shell`, `molten-capabilities-shell`, `molten-actions`, and the kernel are all shard-free.
- **`molten-protocol-session-core`.** `src/protocol/projection.rs` binds the kernel's `choreography::Projector` port to Trellis's verified projection, which stays the authority for projectability; no Trellis code is ported. `src/protocol/relay.rs` keeps `protocol_message_remote_envelope_with_evidence`, and `src/protocol/surface.rs` and `sans/io.rs` report each `ProtocolError` through `Failure::from_kernel`.
- **`molten-dataspace-core`.** `crates/molten-engine-shell/` (re-exported as `molten::engine`) re-exports the kernel at its old paths and keeps the vat fixtures, the Syndicate reference harness (`dataspace/syndicate.rs`), the dataspace cache, envelope text rendering (`Envelope::from_dto`/`to_dto` through the `EnvelopeTextBridge` trait), routing traces, and the Iroh, Wasmtime and Steel adapters. `DataspaceError` converts through its `From` impl in `molten-node-host`.
- **`molten-service-fsm-core`.** `crates/molten-service-hardening-shell/src/{registry,worker_core}/`, `crates/molten-runtime-policy-shell/src/{watchdog,node_profile_config_core}/`, `crates/molten-phases-shell/src/phases/`, and `crates/molten-protocol-cluster-core/src/node_service_fsm_core/mod.rs` are `IOValue` facades over the kernel. The shell keeps the one rule that reads rendered text: `service_summary` scans a record's text form for sensitive markers before the kernel renders the summary. `records_failure` and `lifecycle_failure` send each `ServiceFsmError` through `Failure::from_kernel`.
- **`molten-coordination-core`.** `src/coordination/` keeps the facade under the old function names, the live node monotonic clock behind the kernel's clock port, and `CoordinationClockSeal` (`pacing.rs`), the admission only the shell can issue for a clock. `crates/molten-runtime-policy-shell/src/quorum/` keeps Redb persistence, the `TextCommandScreen` and the serde form of `ClusterConsensusConfig`. `coordination_failure` (`src/coordination/facade.rs`) sends a `CoordinationError` through `Failure::from_kernel`; `runtime_failure` passes a clock-port `Failure` through unchanged.
- **`molten-retention-core`.** `src/retention/` keeps the capability-rooted store (`stockroom`, whose `Shelf` implements `port::Store`), every write and its order (`entry/`), candidate bundle export, materialization and verification (`parcel/`), the Iroh live remote-clearance workflow (`courier/`) and the fixture. Kernel steps return what the shell persists and never write. A `PortError::Kernel` denial converts through `Failure::from_kernel`; a `PortError::Store` failure stays the shell failure it already was. Both conversions are `From` impls in `molten-node-host`.
- **`molten-evidence-proof-core`.** `crates/molten-evidence-cluster-shell/src/{proofs,drift_core,trace_core}/` (signed receipts, drift comparison, and requirement traceability), `src/evidence/chain.rs` (whose `LedgerChainStore` implements `ChainArtifactStore` over the ledger), `crates/molten-runtime-policy-shell/src/lineage_meta/`, `crates/molten-service-hardening-shell/src/hardening_core/`, and `crates/molten-phases-shell/src/proof_trace_core/` keep the `IOValue` signatures. `proof_trace_core` binds `StepReceiptVerifier` to the `molten-phases-shell` lifecycle receipt validation. `evidence_failure` (`crates/molten-evidence-cluster-shell/src/proofs/mod.rs`) maps `EvidenceError::Divergence` to `Failure::harness_divergence` and every other variant through `Failure::from_kernel`. Store failures keep their shell class, except that a payload read during append, the verification `missing-payload` check and the range predicate read still treat any read error as missing evidence, as they did before.
- **`molten-resources-core`.** `crates/molten-runtime-support/src/supplies/` (`molten::supplies`) re-exports the kernel and wraps every fallible kernel function in `molten_node_host::error::Result`, converting with `Failure::from_kernel`. `ResourceIdentity::validate` still returns the kernel's `ResourceError`; shell code calls `validate_resource_identity` for the `Failure` form.
- **`molten-job-dag-core`.** `src/job/dag.rs` and its 30 modules under `src/job/dag/` instantiate the kernel records with `IOValue` and keep the artifact registry, chunk store, ledger, eval cache, typed storage, node state, Octet gates, remote dataspace and processes. `bridge/ports.rs` binds the `DependencyOracle` port to Trellis, `graph::SequenceAdmission` to the selected-sequence registry and `graph::AmbientTokenOrder` to the shell's `IOValue` walk. `src/job/selected/` and `src/job/authoring/` stay textual includes, unedited, because their source text is hashed into selected stage signatures and lowering refs. `bridge/convert.rs` sends each `JobDagError` through `Failure::from_kernel`.
- **`molten-catalog-upgrades-core`.** `src/inventory/`, `src/upgrades/`, `src/extension/`, `src/vault/` and `crates/molten-launch-peering/src/peering/` keep the registry, ledger and chunk-store walks, the stores and `Path` roots, text syntax and fixtures. The catalog classification table stays in `src/inventory/walk/probes.rs`. `src/upgrades/values.rs` binds `SourceGatePort` to the strict Octet source gates. `src/vault/` supplies the value-order sensitive marker that a redaction reason names, because `PackedValue` keeps sets and dictionaries in canonical byte order. `KernelError` converts through its `From` impl in `molten-node-host`; the plugin shell also calls `Failure::from_kernel` directly.

The `<kernel>-no-std` flake checks (`checks.molten-raft-core-no-std` and the sixteen others) come from the `noStdKernels` table in `flake.nix`. Each kernel resolves its own unit graph, `nix/no-std-kernels/<kernel>.build-plan.json` (`unit2nix -p <kernel>`), so the `serde` and `blake3` features of the kernel are never unified with the `std` consumers in `build-plan.json`. `scripts/no-std-kernel-plans.sh` regenerates the plans; `--check` verifies them. Each check enforces:

- **Plan freshness.** At evaluation time the plan must match the crate manifest: the root's default feature set, and each dependency's `default-features` choice and requested features. A negative flips a manifest feature and requires the comparison to reject it. `<kernel>.inputs.b3` must record exactly the resolution inputs: the workspace `Cargo.toml` and `Cargo.lock`, `.cargo/config.toml`, `rust-toolchain.toml`, and the manifest of every local package in the plan. A negative drops one recorded input. At build time `b3sum --check` verifies the bytes of those inputs, so a manifest or lock change without a regenerated plan fails.
- **Linked-crate allowlist.** Every crate linked into the library (the normal-dependency closure, without proc macros) must be on the kernel's reviewed `linkedAllowlist`, and none may enable a `std` feature. A negative adds a `tokio` crate without a `std` feature and requires rejection, so a std-only crate fails by name. The allowlists are empty for the fast-path, composition and runtime-admission kernels, `serde` and `serde_core` for the reliability model, the `blake3` closure plus `serde` for the Wasm policy kernel, and the `molten-core` `no_std` closure for `molten-raft-core`. `molten-preserves-core` allows only the `blake3` closure. The kernels built on it allow that closure plus `molten-preserves-core` and the workspace kernels they depend on: `molten-runtime-admission-core` and `serde` for the dataspace and service-FSM kernels, `molten-dataspace-core` for the service-FSM kernel, the evidence-proof, protocol-session and retention kernels for the catalog-upgrades kernel, and the `molten-core` `no_std` closure for the capability-authority kernel.
- **Build and tests.** The check builds the library from its own plan and runs the lib unit and Hegel tests through `ws.test.check.<kernel>`; a failing test fails the check.
- **Compile probes.** Three `testBuildFailure` builds append `use std::fs::read;`, `use std::time::SystemTime;` and `use std::env::var;` to the kernel's `compileProbeModule`. Each must fail with rustc's unresolved-`std` diagnostic for that file.
- **Source scan.** `scripts/check-no-std-sources.py` rejects `extern crate std` and any `std::` path in production sources. It skips `tests.rs`, `tests/` trees and modules declared only under `#[cfg(test)]`. An explicit `extern crate std;` would still compile, so this scan is what catches it. Two negatives inject `extern crate std;` and a `::std::time::Instant` function into `sourceProbeModule`, a different module from the compile probe, and require the scan to reject each one and name that file.

| Kernel | `compileProbeModule` | `sourceProbeModule` |
| --- | --- | --- |
| `molten-raft-core` | `src/transition.rs` | `src/transition/wire.rs` |
| `molten-fastpath-core` | `src/quorate.rs` | `src/succession.rs` |
| `molten-reliability-model-core` | `src/generator.rs` | `src/fault.rs` |
| `molten-wasm-policy-core` | `src/refs.rs` | `src/component/model.rs` |
| `molten-composition-core` | `src/judgment.rs` | `src/vocabulary.rs` |
| `molten-runtime-admission-core` | `src/ingress.rs` | `src/lib.rs` |
| `molten-preserves-core` | `src/writer.rs` | `src/identity.rs` |
| `molten-capability-authority-core` | `src/actions/usage.rs` | `src/denial.rs` |
| `molten-protocol-session-core` | `src/choreography/projection.rs` | `src/rules.rs` |
| `molten-dataspace-core` | `src/value.rs` | `src/dataspace/turns.rs` |
| `molten-service-fsm-core` | `src/error.rs` | `src/wire.rs` |
| `molten-coordination-core` | `src/timing/time.rs` | `src/record/tokens.rs` |
| `molten-retention-core` | `src/port.rs` | `src/vocab.rs` |
| `molten-evidence-proof-core` | `src/chain/admission/rules.rs` | `src/refs.rs` |
| `molten-resources-core` | `src/records/rules.rs` | `src/informers/stream.rs` |
| `molten-job-dag-core` | `src/ordering/routing.rs` | `src/graph/decode.rs` |
| `molten-catalog-upgrades-core` | `src/failure.rs` | `src/peering/mod.rs` |

The fast-path hygiene check `consensus-fastpath-model-profile` scans `crates/molten-fastpath-core/src` together with the shell. The mixed-view-guard mutant patch of `consensus-fastpath-quint` targets `crates/molten-fastpath-core/src/quorate.rs`. `production-raft-model` model-checks the TLA+ `AspenRaft` specifications and does not read the kernel's Rust source. The ast-grep runtime-authority surfaces (`crates/molten-runtime-support/src/ast_grep_runtime_authority_core/catalog.rs`) also scan the dataspace, service-FSM, capability-authority, resources, evidence-proof, retention, job-DAG and catalog-upgrades kernel sources. `checks.cap-std-store-authority` scans `crates/molten-retention-core/src`, and `checks.node-state-authority` scans `crates/molten-job-dag-core/src`. Each extraction pinned the kernel's canonical bytes and refs against captures from the pre-extraction root code; its change's verification sections list those parity suites. As with `molten-core`, compiling under `no_std` only rules out ambient OS input/output in the kernel at compile time. It does not prove the logic correct, does not replace runtime authority gates, and says nothing about embedded targets.

## Filesystem and Nickel boundaries

`molten-core` contains no `std::fs` calls. The root crate is not uniformly pure. `std::fs::` appears at 781 call sites across 236 files under `src/`. They concentrate in CLI shells (`src/cli/`), node state and daemon shells (`src/node/`), the cluster harness, component RPC, Wasm tooling, and Raft durability. Ongoing node I/O is meant to go through `NodeStateRoot` and typed store roots. See [node-state filesystem authority](node-state-filesystem-authority.md). A `std::fs` call outside those roots is a review finding, not an approved pattern.

Only the harness schema evaluates Nickel in-process: its policy, budget, and capability source checks call `nickel_export_json` in `src/harness/schema/gates/evaluator.rs`, which uses `nickel-lang`. Job-graph construction lowering under the `job-dag-construction` feature (`src/job/authoring/construction*.rs`) does not evaluate in-process. It admits captured modules through `nickel-eval` and runs them in the separate `molten-nickel-eval-worker` process, launched only through `nickel_eval::captured::evaluate_isolated` with an explicitly selected path.

Fixture tests may also run the `nickel` CLI. Policy source (`cairn-policy/default.ncl`, `cairn-policy/contracts.ncl`, and docs contracts) is authored in Nickel and exported to checked JSON. The `contract-export-drift-gate` flake check re-exports `cairn-policy/default.ncl` and fails on any difference from `cairn-policy/generated/cairn-policy.json`. Runtime admission may consume checked exports, canonical refs, or policy-gate receipts; it must not treat Nickel evaluation, Cairn policy export, or policy tooling availability as live authority. An earlier `molten_core::policy` freshness validator duplicated that drift gate without a caller and was removed.

## Stack evidence adapter boundary

Stack inputs from Basalt, UCAN, Trellis, Octet, Valence, Cairn, and Mantle are normalized into evidence-only envelope members. The contract and fixtures live under `docs/stack-evidence-envelope/`:

- `valid.ncl` covers complete Basalt, UCAN, Trellis, Octet, Valence, Cairn, and Mantle refs.
- `missing-role.ncl` denies incomplete envelopes.
- `stale-ref.ncl` denies unsupported/stale ref forms.
- `overbroad-claim.ncl` denies claims that grant runtime authority.

Approved upstream-specific crate usage is limited to adapter, policy/evidence, CLI, or release-evidence shells. Pure runtime cores consume only parsed facts, canonical refs, verification roles, and non-claim summaries.

## Evidence, policy, runtime, and adapter ownership

Representative workflow: a runtime operation with evidence-backed admission.

1. Evidence modules parse or verify receipt values and produce evidence summaries. Evidence-only receipts do not grant authority, provenance trust, transport trust, retention authority, execution permission, or replay trust by themselves.
2. Policy modules make deterministic admission decisions over explicit authority, policy, resource, provenance, retention, and evidence inputs.
3. Runtime modules consume admitted inputs and return planned effects.
4. Adapter shells execute store, transport, executor, clock, or receipt writes after the plan is admitted.

Each domain owns its own admission decision; there is no shared boolean planner. Retention's `admit_destructive_evidence_with_root` is a representative example: it resolves referenced authority, policy, supporting-evidence, and clearance records before any delete. `molten_core::planning` now carries only the `EffectKind` port vocabulary that the world-replay boundary classifies. The earlier generic `plan_*` planners took caller-asserted booleans, had no production caller, and were removed.

## CLI imperative shell boundary

The CLI shell lives in the dedicated vertical shell workspace crate `crates/molten-cli/` (`molten-cli`), which owns Clap parsing, path reads, stdout/stderr, process exit, output files, the `molten` command binary (`crates/molten-cli/src/main.rs`), and the six CLI integration test suites (`cliharness`, `content_replication`, `outside_in`, `worldpromotioncli`, `worldpromotiondenials`, `worldsnapshot`). Command handlers call the domain entry points in `molten` (`molten::blocks`, `molten::custody`, `molten::workload`, `molten::daemon_core`, and others) with parsed inputs.

## Semantic module layout

All five targets of the staged conversion are real module trees with no `parts/**/body.rs` `include!` shards: the node daemon (`src/node/daemon.rs`, see [Node daemon layout](#node-daemon-layout)), the harness schema and the chunk store (described below), retention (`src/retention/mod.rs`) and the job DAG (`src/job/dag.rs`). Retention and the job DAG were converted with their kernel extractions: their decisions moved into `molten-retention-core` and `molten-job-dag-core`, and their shells are the real modules described under [No_std kernel crates](#no-std-kernel-crates). `src/job/dag.rs` still includes `src/job/selected/` and `src/job/authoring/` textually, for the reason in the last rule below. Because `include!`d spans count as macro expansions, Octet's item-level lints (`path_segment_repetition`, `non_trait_imports`, and others) did not inspect the shards; they do inspect the converted modules. Other `parts/**/body.rs` shards remain elsewhere in `src/`. The conversions followed these rules, which also apply to the remaining shards:

- re-export every public item from the entrypoint so `molten::chunk_store::*`, `molten::retention::*`, `molten::job_dag::*`, and `molten::node_daemon::*` keep their paths (explicitly where the list fits the file limit; the node daemon uses one glob per submodule, see below);
- reference other modules by qualified owner path, because Octet's `non_trait_imports` rejects non-trait `use`, and replace shared-scope aliases (`type Result<T>`, forwarding wrappers around `preserves_rail`) with their owner paths;
- name modules so that no contained item repeats a module word (`path_segment_repetition`), and keep each file within 300 lines and each directory within seven Rust files;
- start every item private and raise its visibility only where another module uses it;
- leave `src/job/selected/` and `src/job/authoring/` textually included and unedited. Their source text is hashed into selected-stage signatures (`selected_stage_signature`) and job-lowering provenance refs. Editing them would change canonical job identities, so the job DAG conversion must keep the names they use resolvable in the `workload` scope.

The canonical root module names (`blocks`, `custody`, `workload`, and `daemon_core`) are published directly in `src/lib.rs`, avoiding word repetition (`chunk`, `retention`, etc.) in public item names without needing `compat_module!` alias indirection. Callers import `molten::blocks::*`, `molten::custody::*`, `molten::workload::*`, and `molten::daemon_core::*` directly. A doc test in `src/chunk/store.rs` names former shard items through `molten::blocks::`.

The harness schema (`src/harness/schema.rs`) is converted. It is the real `testbed::schema` module; the former internal name `format` and its `schema` alias module are gone, because no item name repeats `schema` once three private names were renamed (`POLICY_INPUT_ID`, `CAPABILITY_INPUT_ID`, `parse_budget_limits_record`). `schema.rs` declares 50 private child modules with `#[path]`. They are grouped into ten directories under `src/harness/schema/`: `model`, `trace`, `gates`, `grants`, `checks`, `receipts`, `repro`, `redaction`, `preflight`, and `executors`. Each child module owns one responsibility, such as `intake` (suite parsing), `tape` (effect logs), `covenant` (policy preflight material), `evaluator` (in-process Nickel), or `scrub` (bounded redaction traversal). Siblings call each other through `super::<module>::<item>`, and those items are `pub(super)`. Other items stay private. Items used by other harness modules are `pub` and re-exported with `pub use` from `schema.rs`, so `super::schema::*` and `molten::harness::*` paths resolve as before. Their effective visibility is still bounded by the private `schema` module. The shared aliases (`IoValue`, `Result`, `MoltenError`, and others) and the `preserves_rail` forwarding wrappers were replaced by owner paths. Child modules import nothing except the `preserves::ValueImpl` trait, and only where its methods are called. `effect_log_value` is re-exported under `#[cfg(test)]` because only the harness tests call it from outside the module. No schema text, fixture, or source file of this module is hashed into an identity, and canonical encodings are unchanged.

The chunk store (`src/chunk/store.rs`) is converted. The entrypoint mounts each submodule under `src/chunk/store/` with `#[path]`, because a file that `src/lib.rs` loads through `#[path]` resolves nested modules relative to its own directory. It re-exports every public item by name and defines the two crate-visible helpers that other domains call, `hash_chunk` and `read_verified_chunk`. The submodules are:

- `model`: public DTOs;
- `limits`: count and byte bounds;
- `layout`: content paths and immutable writes;
- `integrity`: chunk and blob verification;
- `wire/`: the Preserves codec (`encode`, `decode`, `fields`, `outcome`, `policy`);
- `local/`: put, read, range read, pins, listings, and availability;
- `registry/`: the Redb index (`update`, `survey`);
- `retire/`: GC;
- `history/`: lineage;
- `exchange/`: sync and the Iroh adapter;
- `planner` and `outboard`: traversal plans and remote range readback.

Cross-module references use `crate::blocks::` owner paths. The former local aliases and wrappers now use the owner paths `crate::preserves_rail::`, `crate::bounded::`, `crate::error::`, `preserves::`, and `redb::`. Only trait imports (`redb::Readable*`) remain as `use`. Unit tests live in `store/tests/` and call the public API through `crate::chunk_store::`. Chunk, manifest, and receipt refs, Redb table names, and the on-disk layout are unchanged. No chunk-store source file is hashed into an identity.

Physical source groups also keep domain directories below eight sibling Rust files without adding lexical modules. Coordination-delivery profile and canonical-record tests live in `crates/molten-coordination-delivery/src/tests/contracts/`. The Wasm performance profile and optimization rules live in `molten-wasm-policy-core`. Their shells, which embed the profile export and bind the component profile, live in `src/wasm/performance/policy/`, and the shell tests live in `src/wasm/performance/tests/policy/`. World-benchmark port and canonical-record contracts live in `crates/molten-world-verification/src/world_benchmark/contracts/`. World-distribution catalog loading and synchronization execution live in `src/world_distribution/sync/`. Existing `mod.rs` loaders use `#[path]` to retain the original module names, visibility, and `super` relationships.

### Node daemon layout

`src/node/daemon.rs` mounts the internal root `daemon_core` (public alias `node_daemon`) as a real module tree. Its 61 production shards and 24 test shards under `src/node/parts/daemon/` are gone.

- **Submodules.** The entrypoint declares 81 flat submodules with `#[path]`, one responsibility each, plus the existing `ingress` and `source_binding` modules. Physical directories under `src/node/daemon/` group them, each with at most seven files:
  - `vocabulary/`: limits and public request and outcome records.
  - `access/` and `trust/`: grants, tickets, peer admission, and delegation.
  - `workflow/` and `protocol/`: live workflow bundles and the protocol gate.
  - `records/`: Preserves field readers, validators, receipt parsers, and lifecycle inspection.
  - `encoding/` and `stamping/`: receipt values and summaries.
  - `lifecycle/`, `service/`, and `dispatch/`: local lifecycle, the control service, and dispatch.
  - `live/`, `listen/`, and `preflight/`: live Iroh ingress, sends, listeners, and profiles.
  - `state/`: state-root storage, paths, locks, and current-run tracking.
- **References.** Siblings refer to each other by qualified path, such as `super::storage::read_preserves`. The only `use` items are trait imports (`n0_future::StreamExt`). The former shared aliases (`Result`, `IoValue`, `Path`, `PathBuf`, `MoltenError`, `Ipv4Addr`) are replaced by their owner paths, in `ingress/` as well.
- **Visibility.** Items, fields, and methods stay private unless another daemon submodule or test uses them; those get `pub(super)`. Public items keep `pub`.
- **Re-exports.** The entrypoint has one `pub use self::<module>::*;` for each submodule that holds a public item. An explicit per-item list (about 190 lines) plus the `#[path]` declarations would exceed the 300-line file limit. Outside `daemon_core`, the globs expose only `pub` items.
- **Tests.** `src/node/daemon/tests/` uses the same layout: 30 flat modules under `daemon_core::tests`. The `cfg(test)` helpers that used to sit in the production shards moved to `tests/mod.rs`: the `fs` wrappers, the `Path`/`PathBuf` `NodeStateAuthority` impls, and the test authority refs.
- **ast-grep rules.** The host-path helpers (`config_path`, `startup_path`, `shutdown_path`, `diagnostic_node_state_path`) live in `state/ambient.rs`. It is the only daemon file the node-state ambient-filesystem rule ignores. The root-reacquisition rule lists the modules that now hold the items of the shards it used to list.
- **Alias.** `daemon_core` stays the internal root and `node_daemon` stays its alias. 184 call sites use `node_daemon`. Promoting the alias would repeat `node` in 22 item names, 7 of them public (for example `NodeLifecycleState`).

## Chunk store semantic boundary

| Area | Owner | Boundary |
| --- | --- | --- |
| model and codec | `store/model.rs` DTOs; `store/wire/` Preserves constructors and parsers | In-memory DTOs, canonical bytes, and BLAKE3 refs. |
| verify | `store/integrity.rs`, `store/wire/decode.rs`, `store/wire/policy.rs` | Validation over parsed values. |
| fs_store and index | `store/layout.rs` file writes, `store/local/` operations, `store/registry/` Redb tables | Shell and Redb adapter. |
| exchange | `store/exchange/` peer sync and Iroh publish/fetch, `store/planner.rs`, `store/outboard.rs` remote range readback | Transport adapter shell. |
| retention | `store/local/hold.rs` pin/unpin, `store/retire/` GC admission | Decisions before deletes. |
| lineage | `store/history/` manifest lineage and receipt chains | Evidence-only summaries. |

`molten_core::codec::validate_domain_artifact` is the first domain-owned codec façade used by chunk manifest parsing after canonical ref computation; it validates supported labels, schema identity, and BLAKE3 ref shape before callers consume the parsed manifest. `gc_with_root` deletes only targets whose retention evidence and apply refs pass, and writes a receipt either way.

## Preserves boundary adoption profile

<!-- r[impl molten.runtime_spine.preserves_boundary_profile.docs] -->
<!-- r[impl molten.runtime_spine.preserves_boundary_profile.docs.non_claims] -->

The Preserves adoption profile lives under `docs/preserves-boundary-profile/`. It records artifact family, schema label, canonical-byte requirement, BLAKE3 identity field, adapter owner, core DTO boundary, allowed consumers, and non-claims for node control envelopes, tickets, workflow bundles, receipts, and evidence envelopes. The Nickel contract in `contracts.ncl` is the validator: `valid.ncl` applies it to the shared `fixture.ncl`, and the `contract-export-drift-gate` flake check requires every negative fixture to fail on that contract. A duplicate Rust validator (`molten_core::preserves_profile`) had no production caller and was removed.

Valid fixtures cover canonical node control, ticket, workflow bundle, receipt, and evidence envelope measurements. Negative fixtures fail closed for non-canonical bytes, missing schema labels, stale or uppercase BLAKE3 refs, unsupported consumers, missing non-claims, and raw-Preserves core coupling. Profile success proves canonical boundary identity and adapter placement only; it does not prove transport liveness, actor authority correctness, replay completeness, or Valence Evidence IR acceptance.

## Domain codec façade

The selected high-fan-in Preserves domain is the chunk store. It directly constructs and parses chunk manifests, chunk refs, lineage, receipts, and adapter tickets. The first façade is `molten_core::codec::validate_domain_artifact`, called from chunk manifest parsing to keep domain identity checks in a small in-memory core while preserving canonical Preserves bytes and refs. Positive core tests accept the current chunk manifest schema/ref contract; negative tests reject unsupported labels, schema drift, malformed refs, and missing domain identity.

Shared broad codec helpers remain in `preserves_rail`; they must not import high-level runtime, node, retention, job, plugin, CLI, or adapter domains.

## Retention core/store boundary

Retention ownership: admission (plan gates, destructive-evidence admission, remote clearance refs); plan, apply, execution gate, and audit records; lifecycle and candidate bundles; remote clearance exchange; and store/receipt persistence. `apply_gc_plan_with_root` recomputes the stored plan and re-runs destructive admission before writing an apply receipt or tombstone. Negative tests cover missing authority, missing remote clearance, stale plans, and incomplete indexes.

## Job DAG and node daemon boundaries

Job DAG planning, admission, and scheduling decisions are separate from worker, blob I/O, and remote execution shells. Node daemon state-root I/O, live Iroh transport, and service-loop orchestration are separate from workflow bundle, grant, and ticket decisions and their receipt encoders.

## Harness schema/gate modularity

Harness schema DTOs and report checks are in-memory validation. Repro bundles, redaction, and policy, capability, and UCAN gate evidence are separate concerns. Fixture I/O and command orchestration stay in the harness shell.

## Evidence ledger and registry/catalog boundary

Evidence parsers and verifiers should run over in-memory values before local ledger persistence. Ledger storage owns content-addressed persistence. Registry/catalog modules own classification, search, MCP read-only views, and operator discovery. Registry or catalog presence is evidence only and does not grant authority, provenance, policy, retention, source-gate, execution, or replay trust.

## Operator dogfood and integration boundary

Dogfood, prod-soak, and NixOS VM modules are integration shells. Runtime/node cores must not import operator dogfood, production soak, or VM modules. Their receipts remain evidence-only and do not grant authority, policy, provenance, resource, transport, source-gate, retention, destructive-operation, deployment, or release trust.

## Public API surface

Preferred stable API for new boundary work:

- `molten::core_api::*` for explicit core modules;
- `molten::prelude::*` for ergonomic core and stack evidence imports;
- direct canonical root modules such as `molten::blocks`, `molten::kernel`, and `molten::workload` (with `compat_module!` alias indirection removed).

Current public root modules are classified as:

- stable API: `prelude`, `core_api`, `Failure`, `Result`;
- canonical domain modules: direct `pub mod` declarations in `src/lib.rs` (zero `compat_module!` aliases);
- test support: `test_support` and `test_loopback`.

No hidden module is removed in this slice because the compatibility aliases re-export the historical surface and callers use them. Removing a hidden module requires a separate change that proves all documented aliases and downstream imports continue to compile.

## Phase 2 non-structural `#[path = "..."]` elimination (Wave 21)

Wave 21 eliminated **342** non-structural `#[path = "..."]` remaps across the workspace while keeping 100% public API parity, `#![no_std]` kernel compatibility, and zero regressions on external CI/Tracey/ast-grep/no_std-probe path pins:

| Scope | Before | After | Eliminated | Notes |
| --- | ---: | ---: | ---: | --- |
| `crates/` (all workspace crates) | 166 | 12 | -154 (-92.8%) | All 12 remaining are pinned by `nix/checks/no-std-kernels.nix`, `nix/checks/octet-cairn.nix`, `nix/checks/policy-and-docs.nix`, or `evidence/tracey/` |
| `src/lib.rs` (root crate declarations) | 83 | 33 | -50 (-60.2%) | 3 no-op remaps removed (`capability_qualification`, `spacewasm`, `world_witness`) + 47 unpinned root modules moved to canonical `src/<mod>/` or `src/<mod>.rs` paths |
| `src/` (total across root crate) | 1,464 | 1,276 | -188 (-12.8%) | 50 in `src/lib.rs` + 138 internal submodule `#[path]` attributes eliminated by promoting/flattening moved root modules |
| Workspace total (`src/` + `crates/`) | 1,630 | 1,288 | -342 (-21.0%) | Whole-repo `*.rs` total reduced from `1,704` to `1,362` (`-342`) |

### Remaining pinned `#[path = "..."]` in `crates/` (12 total)

Every remaining `#[path = "..."]` in `crates/` is pinned by an external check or evidence manifest outside `src/`/`crates/`:

- `crates/molten-core/src/lib.rs` (1): `worldcommit/mod.rs` (`world_commit`) — pinned by `nix/checks/octet-cairn.nix`.
- `crates/molten-coordination-core/src/lib.rs` (2): `timing/time.rs` (`chronology`), `record/tokens.rs` (`tokens`) — pinned as `no_std` probes in `nix/checks/no-std-kernels.nix`.
- `crates/molten-dataspace-core/src/lib.rs` (2): `value.rs` (`datum`) pinned in `nix/checks/no-std-kernels.nix`; `turn/mod.rs` (`journal`) pinned via `turn/events.rs` in `evidence/tracey/runtime-spine-content-refs-direct-repairs.json`.
- `crates/molten-evidence-proof-core/src/lib.rs` (2): `traceability/mod.rs` (`conformance`) pinned in `nix/checks/policy-and-docs.nix`; `chain/mod.rs` (`lineage`) pinned in `nix/checks/no-std-kernels.nix`.
- `crates/molten-node-host/src/lib.rs` (1): `node/state/mod.rs` (`node_state`) — pinned via `node/state/publication/records.rs` in `evidence/tracey/inherited-debt-classification.json` (all 16 nested `#[path]` attributes inside `node/state/` were eliminated by converting `node/state.rs` to `node/state/mod.rs`).
- `crates/molten-service-fsm-core/src/lib.rs` (4): `error.rs` (`denial`) pinned in `nix/checks/no-std-kernels.nix`; `service/records/mod.rs` (`roster`), `service/supervision/mod.rs` (`watchdog`), and `service/runtime/mod.rs` (`worker`) pinned in `evidence/tracey/runtime-spine-sam-direct-repairs.json`.

### Remaining pinned `#[path = "..."]` in `src/lib.rs` (33 total)

The 33 remaining top-level remaps in `src/lib.rs` are held in place solely by external pins in `nix/checks/`, `tools/ast-grep/runtime-authority/`, `config/`, `tests/`, or `evidence/tracey/`:

- **ast-grep / `nix/checks/core.nix` / `octet-cairn.nix` / `policy-and-docs.nix` pinned (19):** `blocks` (`chunk/store.rs`), `credential` (`node/identity.rs`), `custody` (`retention/mod.rs`), `daemon_core` (`node/daemon.rs`), `delegation` (`authority/mod.rs`), `lineage` (`evidence/chain.rs`), `machine` (`nixos/vm.rs`), `meshspace` (`remote/dataspace.rs`), `nativehostnode` (`node/nativesystemextension.rs`), `netlink` (`iroh/exchange.rs`), `objects` (`artifacts/mod.rs`), `orchestration` (`coordination/mod.rs`), `proofs` (`evidence/mod.rs`), `test_support` (`test/support.rs`), `trace_core` (`testing/traceability.rs`), `transforms` (`rewrites/mod.rs`), `wasm_performance` (`wasm/performance/mod.rs`), `workload` (`job/dag.rs`), `world_commit` (`worldcommit/mod.rs`).
- **`evidence/tracey/` pinned (7):** `codec` (`preserves/rail.rs`), `collaboration_scope` (`collaborationscope/mod.rs`), `conversation` (`protocol/session.rs`), `journal` (`ledger/mod.rs`), `kernel` (`node/runtime.rs`), `pilot` (`operator/dogfood.rs`), `registry` (`service/records.rs`).
- **`config/` & `tests/` fixture/report pinned (7):** `capabilities_core` (`capability/mod.rs`), `mesh` (`federation/mod.rs`), `migrations` (`upgrades/mod.rs`), `node_service_host` (`node/servicehost/mod.rs`), `node_service_hosting` (`node/servicehosting/mod.rs`), `quality` (`octet/gate.rs`), `testbed` (`harness/mod.rs`).

## Phase 2 internal `src/` `#[path = "..."]` elimination (Wave 22)

Wave 22 eliminated **904** additional unpinned internal `#[path = "..."]` remaps across the largest `src/` subtrees while keeping 100% public API parity, zero external CI/Tracey/ast-grep/no_std-probe path pin regressions, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Scope | Before (Wave 21) | After (Wave 22) | Eliminated | Notes |
| --- | ---: | ---: | ---: | --- |
| `src/` (total across root crate) | 1,276 | 372 | -904 (-70.8%) | `src/lib.rs` unchanged at 33 pinned remaps; internal `src/` submodules reduced from `1,243` to `339` (`-904`, `-72.7%`) |
| `crates/` (all workspace crates) | 12 | 12 | 0 | All 12 remain externally pinned |
| Workspace total (`src/` + `crates/`) | 1,288 | 384 | -904 (-70.2%) | Cumulative Wave 21 + Wave 22 workspace reduction: `1,630 → 384` (`-1,246`, `-76.4%`) |
| Whole repo `*.rs` | 1,363 | 459 | -904 (-66.3%) | Measured via `rg '#\[path\s*=' --glob '*.rs' .` |

Major `src/` subtrees cleaned in Wave 22:

| Subtree | Before | After | Eliminated | Strategy |
| --- | ---: | ---: | ---: | --- |
| `src/cli/` | 198 | 5 | -193 | Mounted `mod cli;` from `src/main.rs` via `src/cli/{mod,core,evidence,ops,runtime,test,workflow}.rs`, unwrapped 24 poetic command wrappers, promoted `reliability/campaigns/`, moved 4 unpinned leaves, removed 161 redundant `#[path]` attributes |
| `src/node/` | 151 | 17 | -134 | Delegated `daemon.rs` → `daemon/mod.rs` and `runtime.rs` → `runtime/mod.rs`; promoted 16 groups in `daemon/mod.rs`, 7 in `daemon/tests/mod.rs`, and 2 in `runtime/mod.rs` with zero pinned file moves |
| `src/live_reliability/` | 121 | 0 | -121 | Promoted all 4 group trees (`mod.rs`, `campaign/mod.rs`, `service/mod.rs`, `service/harness/mod.rs`) and moved remaining unpinned submodules to canonical locations (`100%` eliminated) |
| `src/fabric_consistency/` | 139 | 50 | -89 | Promoted `fastpath/tests/shell.rs`, `fastpath/shell/{mod,node/mod}.rs`, `raft/live_process/fastpath/mod.rs`, `raft/durability/tests/mod.rs`; converted `raft/iroh/tests/mod.rs` and `chaoscontrol/conformance/admission/tests/mod.rs`; stripped redundant `chaoscontrol/conformance` attributes |
| `src/harness/` | 93 | 11 | -82 | Unwrapped `gate`, `executor`, `replay` in `harness/mod.rs`; promoted 10 groups in `schema.rs`, 2 in `gate.rs`, and 2 in `tests/mod.rs`; stripped redundant `runner.rs`, `replay.rs`, `composition/mod.rs` attributes |
| `src/main.rs` + `src/main/` + `src/cliports.rs` | 65 | 3 | -62 | Replaced 55 `#[path = "cli/..."]` mounts with `mod cli;`, mounted `src/main/mod.rs`, deleted dead `src/cliports.rs` and `src/main/ports.rs` |
| `src/collaborationscope/` | 42 | 5 | -37 | Promoted `admission`, `application`, `codec`, and `native` groups; stripped 16 redundant attributes in `native/runtime*` and `simulation`/`fixtures` |
| `src/job/` | 50 | 20 | -30 | Delegated `dag.rs` → `dag/mod.rs` and promoted 10 groups while leaving source-hashed `selected/` and `authoring/` untouched |
| `src/fabric_simulation/` | 34 | 8 | -26 | Promoted `fastpath/mod.rs` (3 groups) and `composition.rs` (2 groups) |
| `src/operator/` | 28 | 4 | -24 | Delegated `dogfood.rs` → `dogfood/mod.rs` and promoted 5 groups (keeping 2 pinned `parts/dogfood/` modules in place) |
| `src/artifacts/`, `src/nixos/`, `src/chunk/`, `src/octet/` | 67 | 12 | -55 | Promoted `artifacts/mod.rs` (3 groups), `nixos/vm/validation.rs` (2 groups) via `vm/mod.rs`, `octet/gate/mod.rs` (2 groups), and `chunk/store/mod.rs` (12 native submodules) |
| `src/evidence/`, `src/coordination/`, `src/fabric_membership/`, `src/fabric_transport/`, `src/fabric_crypto_identity/`, `src/cluster_harness/`, `src/testing/`, `src/system_extension/`, `src/world_promotion/` | 100 | 47 | -53 | Promoted test/group modules and converted unpinned `direct/mod.rs`, `adapter/mod.rs`, `transport/mod.rs`, `traceability/mod.rs`, and `evidence/chain/tests/mod.rs` |

## Phase 2 vertical shell crate extraction #1: `crates/molten-cli` (Wave 23)

Wave 23 extracted the first vertical shell crate, `crates/molten-cli/` (`molten-cli`), out of the root `molten` crate with zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/cli/{core,evidence,ops,runtime,test,workflow}/**` (266 unpinned files) | `crates/molten-cli/src/cli/**` | Moved into `molten-cli` (`crates/molten-cli/src/lib.rs`) |
| `src/main/{mod.rs,root/**,tests/**}` (42 unpinned files) | `crates/molten-cli/src/main/**` | Moved into `molten-cli` (`entrypoint` + `#[cfg(test)] mod tests`) |
| `[[bin]] name = "molten"` (`src/main.rs`) | `crates/molten-cli/src/main.rs` (`molten_cli::run_entrypoint()`) | `molten-cli` owns the sole `molten` binary (`Cargo.toml` sets `autobins = false`; `src/main.rs` remains as an uncompiled legacy path stub for external source-scope gates in `nix/checks/core.nix` and `crates/molten-octet/src/gate/core/scope.rs`) |
| CLI integration tests (`cliharness`, `content_replication`, `outside_in`, `worldpromotioncli`, `worldpromotiondenials`, `worldsnapshot`) | `crates/molten-cli/Cargo.toml` (`[[test]] path = "../../tests/..."`) | Registered on `molten-cli` so `env!("CARGO_BIN_EXE_molten")` binds cleanly without moving files out of `tests/` (`nix/checks/core.nix` ast-grep paths stay intact) |
| `src/cli/ops/dogfood/{archive,io}.rs`, `src/cli/runtime/repro/bundle.rs` (+ `bundle/unpack.rs`), `src/cli/ops/node/lifecycle/linuxobservation.rs`, `src/cli/ops/parts/traceability/{command,config,helpers,scan}.rs`, `src/main/tests/ops/helpers.rs` (10 files) | `crates/molten-cli/src/cli/ops/dogfood/{archive,io}.rs`, `crates/molten-cli/src/cli/runtime/repro/{bundle.rs,bundle/unpack.rs}`, `crates/molten-cli/src/cli/ops/node/lifecycle/hosting/linuxobservation.rs`, `crates/molten-cli/src/cli/ops/traceability/{command,config,helpers,scan}.rs`, `crates/molten-cli/src/main/tests/ops/helpers.rs` | Moved cleanly into `molten-cli` with zero non-test out-of-crate `#[path]` mounts (`nix/checks/core.nix`, `tools/ast-grep/`, and `molten-runtime-support` updated to the new paths so isolated `unit2nix` builds of `molten-cli` and `molten-startup-source-binding` succeed cleanly) |

Registration: `molten-cli` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `moltenPkg`, `buildCandidate`, `molten-kache`), and `license-policy.tsv`.

## Phase 2 vertical shell crate extraction #2: `crates/molten-vault-shell` (Wave 24)

Wave 24 extracted the second vertical shell crate, `crates/molten-vault-shell/` (`molten-vault-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/vault_authority/mod.rs` | `crates/molten-vault-shell/src/lib.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-vault-shell` depending only on `molten-vault-core` + existing HTTP/Iroh/Tokio/Clap workspace deps; re-exported in `src/lib.rs` via `pub use molten_vault_shell as vault_authority;` so `molten-cli` (`molten vault ...`) keeps working unchanged |
| `src/vault_authority/{client,http,iroh,persist,service,store,tests}.rs` | `crates/molten-vault-shell/src/{client,http,iroh,persist,service,store,tests}.rs` | Moved cleanly (`src/vault_authority/` removed); root `Cargo.toml` drops direct `hyper`, `hyper-util`, and `http-body-util` edges onto `molten-vault-shell` |
| Standalone minimal-TCB `aspen-vault` daemon/CLI | `crates/molten-vault-shell/src/bin/aspen-vault.rs` + `crates/molten-vault-shell/src/cli/{mod,spec,runner}.rs` | New `[[bin]] name = "aspen-vault"` supporting `serve`, `put`, `list`, `rotate`, `revoke-machine`, `restore-machine`, and `audit` without compiling Wasmtime, Steel, Nickel, Redb, or root `molten` |

Registration: `molten-vault-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-vault-shell`, `packages.aspen-vault`), and `license-policy.tsv`.

## Phase 2 vertical shell crate extraction #3: `crates/molten-executable-extent` (Wave 25)

Wave 25 extracted the third vertical shell crate, `crates/molten-executable-extent/` (`molten-executable-extent`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/executable_extent/mod.rs` | `crates/molten-executable-extent/src/lib.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-executable-extent` depending only on `molten-core` (`default-features = false, features = ["executable-extents"]`), `executable-extent-{core,conformance,linux}`, `artifact-{auth,binding}-core`, `cap-std`, `cap-fs-ext`, `blake3`, `data-encoding`, and `serde`/`serde_json`; re-exported in `src/lib.rs` behind `#[cfg(feature = "executable-extents")]` via `pub use molten_executable_extent as executable_extent;` |
| `src/executable_extent/{ports,record,store}.rs`, `orchestrator/{mod,mapping}.rs`, `producer/{mod,admission,conformance,model,review}.rs` | `crates/molten-executable-extent/src/{ports,record,store}.rs`, `orchestrator/{mod,mapping}.rs`, `producer/{mod,admission,conformance,model,review}.rs` | Moved cleanly (`src/executable_extent/` removed); root `Cargo.toml` drops direct `executable-extent-linux` and `executable-extents`→`data-encoding` edges onto `molten-executable-extent`, and standalone integration tests live in `crates/molten-executable-extent/tests/consumer.rs` |

Registration: `molten-executable-extent` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, optional `[dependencies]`, `[features] executable-extents`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `artifactCargoDependencies`, `executableExtentDependencies`, `packages.molten-executable-extent`), `nix/checks/octet-cairn.nix`, `docs/technical/execution/executable-extent-trust-boundary.md`, and `license-policy.tsv`.

## Phase 2 vertical shell crate extraction #4: `crates/molten-preserves-shell` (Wave 27)

Wave 27 extracted the fourth vertical shell crate, `crates/molten-preserves-shell/` (`molten-preserves-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `#[path = ...]` remaps, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/preserves/rail.rs` (`#[path = "preserves/rail.rs"] pub mod codec;` in `src/lib.rs`) | `crates/molten-preserves-shell/src/lib.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-preserves-shell` depending only on `molten-preserves-core`, `molten-node-host`, `preserves`, `blake3`, `num-bigint`, and `serde` (with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_preserves_shell as codec;` (eliminating the `#[path]` remap in `src/lib.rs` and dropping direct `num-bigint` from root `Cargo.toml`) |
| `src/preserves/parts/rail/p00{1,3,4,5,8}/body.rs`, `src/preserves/rail/{fields,inspection,validation}.rs` | `crates/molten-preserves-shell/src/{encoding,builders,toolkit,schemas,scan,fields,inspection,validation}.rs` + `bounded.rs` | Moved to canonical standard Rust module files with zero `#[path]` attributes (`src/preserves/` removed) |
| `src/preserves/bridge/{bounds,encode,refs,scan,values}.rs` & `bridge/tests/{buildparity,denials,differential,throughput,viewparity}.rs` | `crates/molten-preserves-shell/src/bridge/{mod,bounds,encode,refs,scan,values}.rs` & `bridge/tests/{mod,buildparity,denials,differential,throughput,viewparity}.rs` | Moved to standard submodule tree (`packed_bounds` re-exported as `pub use self::bridge::bounds as packed_bounds;`) |
| `src/preserves/rail/tests/{mod,embedded}.rs`, `src/preserves/parts/rail/tests/m000/p00{0,1,2}/body.rs` | `crates/molten-preserves-shell/src/tests/{mod,core,boundary,embedded,toolkit}.rs` | Moved to canonical unit/Hegel test modules |

Registration: `molten-preserves-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-preserves-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `crates/molten-node-host/Cargo.toml` (`molten-core` switched to `default-features = false` so `basalt`/`tokio`/`redb` never enter `molten-node-host` or `molten-preserves-shell`), `license-policy.tsv`, `config/testing/ignored-tests.toml`, `evidence/tracey/runtime-spine-{,content-refs-}direct-repairs.{ncl,json}`, and `docs/technical/{envelopes,foundations}/*.md`.

## Phase 2 vertical shell crate extraction #5: `crates/molten-prolly-map` (Wave 28)

Wave 28 extracted the fifth vertical shell crate, `crates/molten-prolly-map/` (`molten-prolly-map`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/prolly_map/mod.rs` (`pub mod prolly_map;` in `src/lib.rs`) | `crates/molten-prolly-map/src/lib.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-prolly-map` depending only on `molten-core` (`default-features = false`), `molten-node-host`, `molten-preserves-shell`, `preserves`, `blake3`, `redb`, `serde`, `serde_json`, and optional `art`/`marble` behind `marble-object-store` (with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_prolly_map as prolly_map;` |
| `src/prolly_map/{ports,records,service,store,storeretention,storesession}.rs`, `selection/{mod,dispatch}.rs`, `marble/{mod,backend,executor,retention}.rs` | `crates/molten-prolly-map/src/{ports,records,service,store,storeretention,storesession}.rs`, `selection/{mod,dispatch}.rs`, `marble/{mod,backend,executor,retention}.rs` | Moved cleanly (`src/prolly_map/` removed); root `Cargo.toml` drops direct optional `art`/`marble` edges and forwards `marble-object-store = ["molten-prolly-map/marble-object-store"]` |
| `src/prolly_map/tests/{mod,faults,local,profile,scale_profile,selection,support,uncertain}.rs`, `tests/marble/{mod,faults,measure}.rs` | `crates/molten-prolly-map/src/tests/{mod,faults,local,profile,scale_profile,selection,support,uncertain}.rs`, `tests/marble/{mod,faults,measure}.rs` | Moved cleanly with crate-local `tempfile` workspace helper replacing `crate::test_support::process_workspace` |

Registration: `molten-prolly-map` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[features] marble-object-store`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-prolly-map`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, `config/testing/ignored-tests.toml`, `docs/atlas.{ncl,md,html}`, `docs/source-sensitive-pages.md`, and `docs/technical/world-state/history-independent-semantic-maps.md`.

## Phase 2–3 `unit2nix` 20-plan sync & `license-boundary` green gate (Wave 29)

Wave 29 synchronized all **20** `unit2nix` build plans (`build-plan.json`, `release-policy-build-plan.json`, `molten-core-no-std-build-plan.json`, and all 17 `nix/no-std-kernels/*.build-plan.json` + `.inputs.b3` digests) against the post-extraction `Cargo.lock` (covering all 29 workspace members, including the 5 extracted vertical shell crates `molten-cli`, `molten-vault-shell`, `molten-executable-extent`, `molten-preserves-shell`, and `molten-prolly-map`, with normalized `/workspace` paths and zero host-home path leaks), added the missing `crates/molten-raft-runtime/Cargo.toml` rule to `license-policy.tsv` so `checks.license-boundary` passes 100% green, and added standalone binary integration tests in `crates/molten-vault-shell/tests/clibin.rs` (`env!("CARGO_BIN_EXE_aspen-vault")`) so unmodified `unit2nix --workspace` emits `aspen-vault` in `crateBin` and `nix build .#packages.x86_64-linux.aspen-vault` produces a working standalone `$out/bin/aspen-vault` binary.

## Phase 2 vertical shell crate extraction #6: `crates/molten-world-ops` (Wave 30)

Wave 30 extracted the sixth vertical shell crate, `crates/molten-world-ops/` (`molten-world-ops`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_branch_authority/` (9 files: `mod.rs`, `ports.rs`, `promotion.rs`, `records.rs`, `records/vocabulary.rs`, `service.rs`, `tests.rs`, `tests/{cases,fixture}.rs`) | `crates/molten-world-ops/src/world_branch_authority/` | Moved into `#![forbid(unsafe_code)]` crate `molten-world-ops` depending only on `molten-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `preserves`, `blake3`, and `bounded-exec` (dev-only `basalt`, `serde_json`, with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_world_ops::world_branch_authority;` |
| `src/world_operator/` (8 files: `mod.rs`, `ports.rs`, `records.rs`, `service.rs`, `tests.rs`, `tests/support.rs`, `tests/support/{handler,request}.rs`) | `crates/molten-world-ops/src/world_operator/` | Moved cleanly (`src/world_operator/` removed); re-exported in `src/lib.rs` via `pub use molten_world_ops::world_operator;` |
| `src/world_state_oracle/` (5 files: `mod.rs`, `ports.rs`, `process.rs`, `records.rs`, `tests.rs`) | `crates/molten-world-ops/src/world_state_oracle/` | Moved cleanly (`src/world_state_oracle/` removed, preserving exact `process.rs` BLAKE3 digest `a4b36a1a46cff61a2c4efb5fa4bbd26778467d65b9cc511197470607ac3e393a`); re-exported in `src/lib.rs` under `#[cfg(feature = "doltlite-oracle")] pub use molten_world_ops::world_state_oracle;` |

Registration: `molten-world-ops` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-ops`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/{core,policy-and-docs}.nix`, `nix/feature-matrix.nix`, `license-policy.tsv`, `config/capability-report/capabilities.json`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #7: `crates/molten-world-verification` (Wave 32)

Wave 32 extracted the seventh vertical shell crate, `crates/molten-world-verification/` (`molten-world-verification`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_faults/` (8 files: `mod.rs`, `ports.rs`, `records.rs`, `records/subscriber.rs`, `service.rs`, `tests/{mod,harness,support}.rs`) | `crates/molten-world-verification/src/world_faults/` | Moved into `#![forbid(unsafe_code)]` crate `molten-world-verification` depending only on `molten-core`, `molten-node-host`, `molten-preserves-shell`, `preserves`, `blake3`, `chaoscontrol-snapshot-descriptor`, `serde`, and `serde_json` (dev-only `tempfile`, with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_world_verification::world_faults;` |
| `src/world_benchmark/` (11 files: `mod.rs`, `chaoscontrol.rs`, `contracts/{ports,records}.rs`, `fixture.rs`, `instrumentation.rs`, `projection.rs`, `service.rs`, `tests.rs`, `tests/{service,support}.rs`) | `crates/molten-world-verification/src/world_benchmark/` | Moved cleanly (`src/world_benchmark/` removed); re-exported in `src/lib.rs` via `pub use molten_world_verification::world_benchmark;` |

Registration: `molten-world-verification` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-verification`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #8: `crates/molten-launch-peering` (Wave 33)

Wave 33 extracted the eighth vertical shell crate, `crates/molten-launch-peering/` (`molten-launch-peering`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/launch/` (11 files: `mod.rs`, `bindings.rs`, `candidate.rs`, `checks.rs`, `deployment.rs`, `drills.rs`, `types.rs`, `tests/{mod,drills,release,security}.rs`) | `crates/molten-launch-peering/src/launch/` | Moved into `#![forbid(unsafe_code)]` crate `molten-launch-peering` depending only on `molten-catalog-upgrades-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (zero dev-dependencies, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_launch_peering::launch;` |
| `src/peering/` (6 files: `mod.rs`, `handoff.rs`, `promotion.rs`, `session.rs`, `subscriber.rs`, `tests.rs`) | `crates/molten-launch-peering/src/peering/` | Moved cleanly (`src/peering/` removed); re-exported in `src/lib.rs` via `pub use molten_launch_peering::peering;` |

Registration: `molten-launch-peering` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-launch-peering`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #9: `crates/molten-world-commit-merge` (Wave 34)

Wave 34 extracted the ninth vertical shell crate, `crates/molten-world-commit-merge/` (`molten-world-commit-merge`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_merge/` (12 files: `mod.rs`, `ports.rs`, `records.rs`, `service.rs`, `tests.rs`, `tests/{core,failures,publication}.rs`, `tests/migrations/{mod,cases,fixture,tamper}.rs`) | `crates/molten-world-commit-merge/src/world_merge/` | Moved into `#![forbid(unsafe_code)]` crate `molten-world-commit-merge` depending only on `artifact-auth-core`, `blake3`, `molten-core`, `molten-node-host`, `molten-preserves-shell`, `preserves`, and `valence` (dev-only `preserves-schema`, with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_world_commit_merge::world_merge;` |
| `src/worldcommit/` (7 files: `mod.rs`, `codec.rs`, `records.rs`, `shell.rs`, `store.rs`, `wire.rs`, `tests.rs`) | `crates/molten-world-commit-merge/src/world_commit/` | Moved cleanly (`src/worldcommit/` removed and the `#[path = "worldcommit/mod.rs"]` remap in `src/lib.rs` eliminated); re-exported in `src/lib.rs` via `pub use molten_world_commit_merge::world_commit;` |

Registration: `molten-world-commit-merge` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-commit-merge`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/` (including `docs/atlas.ncl`, `docs/atlas.md`, and `docs/atlas.html`).

## Phase 2 vertical shell crate extraction #10: `crates/molten-runtime-support` (Wave 35)

Wave 35 extracted the tenth vertical shell crate, `crates/molten-runtime-support/` (`molten-runtime-support`), out of the root `molten` crate (crossing 100+ extracted files) with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/supplies/` (7 files: `mod.rs`, `laws.rs`, `values.rs`, `parity/{mod,grants,records,refusals}.rs`) | `crates/molten-runtime-support/src/supplies/` | Moved into `#![forbid(unsafe_code)]` crate `molten-runtime-support` depending only on `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-resources-core`, and `preserves` (dev-only `hegeltest`, with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_runtime_support::supplies;` |
| `src/burnin/` (4 files: `mod.rs`, `checks.rs`, `types.rs`, `tests.rs`) | `crates/molten-runtime-support/src/burnin/` | Moved cleanly (`src/burnin/` removed); re-exported in `src/lib.rs` via `pub use molten_runtime_support::burnin;` |
| `src/ast_grep_runtime_authority_core/` (8 files: `mod.rs`, `catalog.rs`, `checks.rs`, `identity.rs`, `profile.rs`, `tests/{mod,profile,receipts}.rs`) | `crates/molten-runtime-support/src/ast_grep_runtime_authority_core/` | Moved cleanly (`src/ast_grep_runtime_authority_core/` removed); re-exported in `src/lib.rs` via `pub use molten_runtime_support::ast_grep_runtime_authority_core;` |

Registration: `molten-runtime-support` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-runtime-support`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #11: `crates/molten-spacewasm` (Wave 36)

Wave 36 extracted the eleventh vertical shell crate, `crates/molten-spacewasm/` (`molten-spacewasm`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/spacewasm/` (27 files: `mod.rs`, `admission.rs`, `allocation.rs`, `authority.rs`, `continuation.rs`, `engine.rs`, `engine/{state,terminal,tests}.rs`, `evidence.rs`, `evidencetests.rs`, `fixture.rs`, `fixtureauthority.rs`, `fixtureeffects.rs`, `host.rs`, `inspection.rs`, `machine.rs`, `operator.rs`, `operator/{preparation,smoke}.rs`, `process.rs`, `profile.rs`, `receipt.rs`, `replay.rs`, `status.rs`, `stream.rs`, `tests.rs`) | `crates/molten-spacewasm/src/` | Moved into workspace crate `molten-spacewasm` (`#[forbid(unsafe_code)]` enforced on all 16 safe modules; `unsafe` confined solely to NASA SpaceWasm's `extern "C"` allocator/stream FFI modules `allocation`/`stream` and verifier process-group `kill` in `process`) depending only on `basalt`, `blake3`, `cap-std`, `molten-preserves-shell`, `preserves`, `serde`, `serde_json`, `spacewasm`, and `wasmparser` (dev-only `tempfile`, `wat`, with zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` behind `#[cfg(feature = "spacewasm-pilot")]` via `pub use molten_spacewasm as spacewasm;` |

Registration: `molten-spacewasm` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, optional `[dependencies]`, `[features] spacewasm-pilot`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-spacewasm`), `license-policy.tsv`, `config/testing/ignored-tests.toml`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #12: `crates/molten-transport-fabric` (Wave 37)

Wave 37 extracted the twelfth vertical shell crate, `crates/molten-transport-fabric/` (`molten-transport-fabric`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/transport/` (15 files: `mod.rs`, `catalog.rs`, `codec.rs`, `export.rs`, `intake.rs`, `marks.rs`, `routing.rs`, `samples.rs`, `sessions.rs`, `telemetry.rs`, `types.rs`, `tests/{mod,cases,probes,support}.rs`) | `crates/molten-transport-fabric/src/transport/` | Moved into `#![forbid(unsafe_code)]` crate `molten-transport-fabric` depending only on `molten-core` (`default-features = false`), `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (zero dev-dependencies, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_transport_fabric::transport;` |
| `src/fabric/` (6 files: `mod.rs`, `audit.rs`, `canonical.rs`, `encode.rs`, `port.rs`, `tests.rs`) | `crates/molten-transport-fabric/src/fabric/` | Moved cleanly (`src/fabric/` removed); re-exported in `src/lib.rs` via `pub use molten_transport_fabric::fabric;` |

Registration: `molten-transport-fabric` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-transport-fabric`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, `config/testing/safety-suppressions.toml`, `crates/molten-runtime-support/src/ast_grep_runtime_authority_core/catalog.rs`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #13: `crates/molten-fabric-execution` (Wave 38)

Wave 38 extracted the thirteenth vertical shell crate, `crates/molten-fabric-execution/` (`molten-fabric-execution`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/fabric_execution/` (14 files: `mod.rs`, `canonical/{mod,records}.rs`, `handle.rs`, `live.rs`, `mechanics.rs`, `ports.rs`, `simulation.rs`, `tests.rs`, `tests/{binding,interpreter,live,simulation,stdin}.rs`) | `crates/molten-fabric-execution/src/` | Moved into `#![forbid(unsafe_code)]` crate `molten-fabric-execution` depending only on `blake3`, `bounded-exec`, `molten-core` (`default-features = false`), `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, and `rustix` (`fs`) (dev-only `tempfile`, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_fabric_execution as fabric_execution;`; the two `system_extension::compose_execution_fabric`-coupled tests from `tests/simulation.rs` relocated to `src/system_extension/tests/execution.rs` so all tests pass with zero crate cycle |

Registration: `molten-fabric-execution` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-fabric-execution`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/policy-and-docs.nix`, `license-policy.tsv`, `config/capability-report/capabilities.json`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #14: `crates/molten-local-materialization` (Wave 39)

Wave 39 extracted the fourteenth vertical shell crate, `crates/molten-local-materialization/` (`molten-local-materialization`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/local_store/` (2 files: `mod.rs`, `tests.rs`) | `crates/molten-local-materialization/src/local_store/` | Moved into `#![forbid(unsafe_code)]` crate `molten-local-materialization` depending only on `cap-fs-ext`, `cap-std`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `preserves`, and `tar` (dev-only `tempfile`, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_local_materialization::local_store;` |
| `src/materialization.rs` + `src/materialization/` (10 files: `mod.rs`, `archive.rs`, `codec.rs`, `fs.rs`, `plan.rs`, `receipt.rs`, `root.rs`, `tests.rs`, `tests/{archive,core}.rs`) | `crates/molten-local-materialization/src/materialization/` | Moved cleanly (`src/materialization.rs` and `src/materialization/` removed); re-exported in `src/lib.rs` via `pub use molten_local_materialization::materialization;` |

Registration: `molten-local-materialization` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-local-materialization`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/core.nix` (`cap-std-test-workspaces`), `tools/ast-grep/runtime-authority/rules/test-ambient-temp-workspace.yml`, `crates/molten-runtime-support/src/ast_grep_runtime_authority_core/catalog.rs`, `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #15: `crates/molten-dedupe` (Wave 40)

Wave 40 extracted the fifteenth vertical shell crate, `crates/molten-dedupe/` (`molten-dedupe`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/dedupe/` (10 files: `mod.rs`, `check.rs`, `codec.rs`, `decisions.rs`, `model.rs`, `publication.rs`, `store.rs`, `tests/{mod,cases,core}.rs`) | `crates/molten-dedupe/src/` (`mod.rs` -> `lib.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-dedupe` depending only on `molten-coordination-core`, `molten-local-materialization`, `molten-node-host`, `molten-preserves-shell`, `preserves`, `redb`, and `transactional-reconciliation-core` (dev-only `tempfile`, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_dedupe as dedupe;` |

Registration: `molten-dedupe` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-dedupe`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #16: `crates/molten-profile-config-core` (Wave 41)

Wave 41 extracted the sixteenth vertical shell crate, `crates/molten-profile-config-core/` (`molten-profile-config-core`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/config_portability_core/` (2 files: `mod.rs`, `tests.rs`) | `crates/molten-profile-config-core/src/config_portability_core/` | Moved into `#![forbid(unsafe_code)]` crate `molten-profile-config-core` depending only on `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `preserves`, and optional target-gated `flux-profiler` (zero dev-dependencies, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_profile_config_core::config_portability_core;` |
| `src/context_profile_core/` (4 files: `mod.rs`, `model.rs`, `codec.rs`, `tests.rs`) | `crates/molten-profile-config-core/src/context_profile_core/` | Moved cleanly (`src/context_profile_core/` removed); re-exported in `src/lib.rs` via `pub use molten_profile_config_core::context_profile_core;` |
| `src/effective_config_core/` (3 files: `mod.rs`, `selection.rs`, `tests.rs`) | `crates/molten-profile-config-core/src/effective_config_core/` | Moved cleanly (`src/effective_config_core/` removed); re-exported in `src/lib.rs` via `pub use molten_profile_config_core::effective_config_core;` |
| `src/release_profile_core/` (3 files: `mod.rs`, `helpers.rs`, `validate.rs`) | `crates/molten-profile-config-core/src/release_profile_core/` | Moved cleanly (`src/release_profile_core/` removed); re-exported in `src/lib.rs` via `pub use molten_profile_config_core::release_profile_core;` |
| `src/pilot_readiness.rs` (1 file) | `crates/molten-profile-config-core/src/pilot_readiness.rs` | Moved cleanly (`src/pilot_readiness.rs` removed); re-exported in `src/lib.rs` via `pub use molten_profile_config_core::pilot_readiness;` |
| `src/profiling.rs` (1 file) | `crates/molten-profile-config-core/src/profiling.rs` | Moved cleanly (`src/profiling.rs` removed); optional `profiler`/`profiler-alloc`/`profiler-disabled`/`profiler-perf` features forwarded from root `Cargo.toml`; re-exported in `src/lib.rs` via `pub use molten_profile_config_core::profiling;` |

Registration: `molten-profile-config-core` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[features]`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-profile-config-core`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #17: `crates/molten-protocol-cluster-core` (Wave 42)

Wave 42 extracted the seventeenth vertical shell crate, `crates/molten-protocol-cluster-core/` (`molten-protocol-cluster-core`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/raft_membership_core/` (2 files: `mod.rs`, `tests.rs`) | `crates/molten-protocol-cluster-core/src/raft_membership_core/` | Moved into `#![forbid(unsafe_code)]` crate `molten-protocol-cluster-core` depending only on `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-protocol-session-core`, `molten-service-fsm-core`, `preserves`, and `schema-identity-core` (dev-only `schema-identity-conformance`, zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/lib.rs` via `pub use molten_protocol_cluster_core::raft_membership_core;` |
| `src/propagation_core/` (2 files: `mod.rs`, `surface.rs`) | `crates/molten-protocol-cluster-core/src/propagation_core/` | Moved cleanly (`src/propagation_core/` removed); re-exported in `src/lib.rs` via `pub use molten_protocol_cluster_core::propagation_core;` |
| `src/node_service_fsm_core/` (2 files: `mod.rs`, `tests.rs`) | `crates/molten-protocol-cluster-core/src/node_service_fsm_core/` | Moved cleanly (`src/node_service_fsm_core/` removed); re-exported in `src/lib.rs` via `pub use molten_protocol_cluster_core::node_service_fsm_core;` |
| `src/schema_identity_core_pilot.rs` (1 file) | `crates/molten-protocol-cluster-core/src/schema_identity_core_pilot/mod.rs` | Moved cleanly (`src/schema_identity_core_pilot.rs` removed); re-exported in `src/lib.rs` via `pub use molten_protocol_cluster_core::schema_identity_core_pilot;` |
| `src/sans_io_protocol_core.rs` (1 file) | `crates/molten-protocol-cluster-core/src/sans_io_protocol_core/mod.rs` | Moved cleanly (`src/sans_io_protocol_core.rs` removed); re-exported in `src/lib.rs` via `pub use molten_protocol_cluster_core::sans_io_protocol_core;` |

Registration: `molten-protocol-cluster-core` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-protocol-cluster-core`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #18: `crates/molten-evidence-cluster-shell` (Wave 43)

Wave 43 extracted the eighteenth vertical shell crate, `crates/molten-evidence-cluster-shell/` (`molten-evidence-cluster-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/evidence/{mod.rs,tests.rs}` (2 files; `src/evidence/chain.rs`, `chain/`, `parts/` stay in root `molten::lineage`) | `crates/molten-evidence-cluster-shell/src/proofs/{mod.rs,tests.rs}` | Moved into `#![forbid(unsafe_code)]` crate `molten-evidence-cluster-shell` depending only on `kamacite-core`, `molten-core`, `molten-evidence-proof-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (dev-only `hegeltest`, `serde`, `serde_json`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); `packed`, `unpacked`, and `evidence_failure` exported `pub`; re-exported in `src/lib.rs` via `pub use molten_evidence_cluster_shell::proofs;` |
| `src/drift_core/` (3 files: `mod.rs`, `tests/{mod,cases}.rs`) | `crates/molten-evidence-cluster-shell/src/drift_core/` | Moved cleanly (`src/drift_core/` removed); re-exported in `src/lib.rs` via `pub use molten_evidence_cluster_shell::drift_core;` |
| `src/cluster.rs`, `src/cluster/` (5 files: `cluster.rs`, `diagnostics.rs`, `encoding.rs`, `plan.rs`, `tests.rs`) | `crates/molten-evidence-cluster-shell/src/cluster.rs`, `crates/molten-evidence-cluster-shell/src/cluster/` | Moved cleanly (`src/cluster.rs` and `src/cluster/` removed); re-exported in `src/lib.rs` via `pub use molten_evidence_cluster_shell::cluster;` |
| `src/testing/traceability.rs`, `src/testing/tests/traceability/` (6 files), `src/testing/traceability/parts/tests/p001/body.rs` (1 file) | `crates/molten-evidence-cluster-shell/src/trace_core/{mod.rs,tests/{mod,audit,laws,ledger,manifests,proofs,support}.rs}` | Moved cleanly (`src/testing/` removed, eliminating the `parts/tests/p001/body.rs` path remap); re-exported in `src/lib.rs` via `pub use molten_evidence_cluster_shell::trace_core;` |
| `src/live_binding_adoption.rs`, `src/live_binding_adoption/tests.rs`, `src/parts/live_binding_adoption/p000/body.rs` (3 files) | `crates/molten-evidence-cluster-shell/src/live_binding_adoption/{mod.rs,tests.rs}` | Folded cleanly into `live_binding_adoption/mod.rs` (`src/live_binding_adoption*` and `src/parts/` removed); re-exported in `src/lib.rs` via `pub use molten_evidence_cluster_shell::live_binding_adoption;` |

Registration: `molten-evidence-cluster-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-evidence-cluster-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/policy-and-docs.nix`, `license-policy.tsv`, `src/remediator/surfaces.rs`, `cairn-policy/`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #19: `crates/molten-distributed-multinode-core` (Wave 44)

Wave 44 extracted the nineteenth vertical shell crate, `crates/molten-distributed-multinode-core/` (`molten-distributed-multinode-core`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/federation/hints.rs` (1 file) | `crates/molten-distributed-multinode-core/src/federation_hints/mod.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-distributed-multinode-core` depending only on `molten-core`, `molten-evidence-cluster-shell`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); re-exported in `src/federation/mod.rs` via `pub use molten_distributed_multinode_core::federation_hints as hints;` |
| `src/remote/parts/dataspace/p005/body.rs`, `src/remote/parts/dataspace/p009/body.rs`, `src/remote/dataspace/tests/traversal.rs` (3 files) | `crates/molten-distributed-multinode-core/src/remote_traversal/{mod,helpers,tests}.rs` | Moved cleanly (`src/remote/parts/dataspace/p005/`, `p009/`, and `src/remote/dataspace/tests/traversal.rs` removed); traversal types and functions re-exported in `src/remote/dataspace.rs` |
| `src/distributed_core/` (16 files) | `crates/molten-distributed-multinode-core/src/distributed_core/` | Moved cleanly (`src/distributed_core/` removed); internal `federation_hints` and `remote_traversal` references wired within the crate; `trace_core` imported from `molten_evidence_cluster_shell::trace_core`; re-exported in `src/lib.rs` via `pub use molten_distributed_multinode_core::distributed_core;` |
| `src/multinode_core/` (14 files) | `crates/molten-distributed-multinode-core/src/multinode_core/` | Moved cleanly (`src/multinode_core/` removed); keeps `crate::distributed_core` internal; re-exported in `src/lib.rs` via `pub use molten_distributed_multinode_core::multinode_core;` |

Registration: `molten-distributed-multinode-core` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-distributed-multinode-core`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #20: `crates/molten-service-hardening-shell` (Wave 45)

Wave 45 extracted the twentieth vertical shell crate, `crates/molten-service-hardening-shell/` (`molten-service-hardening-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/service/records.rs`, `src/service/records/tests/{fixtures,parity}.rs`, pure facade tests from `src/service/records/tests.rs` (4 files; ledger/catalog integration test kept in `src/service/records_tests.rs`) | `crates/molten-service-hardening-shell/src/registry/{mod.rs,tests/{mod,fixtures,parity}.rs}` | Moved into `#![forbid(unsafe_code)]` crate `molten-service-hardening-shell` depending only on `molten-evidence-cluster-shell`, `molten-evidence-proof-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-service-fsm-core`, and `preserves` (zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, Hyper, or Iroh); `records_failure` exported `pub`; pure facade and golden parity tests run directly in `molten-service-hardening-shell`; re-exported in `src/lib.rs` via `pub use molten_service_hardening_shell::registry;` |
| `src/worker_core/{mod,parity,tests}.rs` (3 files) | `crates/molten-service-hardening-shell/src/worker_core/{mod,parity,tests}.rs` | Moved cleanly (`src/worker_core/` removed); keeps `crate::registry` internal; re-exported in `src/lib.rs` via `pub use molten_service_hardening_shell::worker_core;` |
| `src/capability_qualification/matrix.rs` (`Entry`, `entries`, `entry`) | `crates/molten-service-hardening-shell/src/evidence_matrix.rs` | Pure `tests/evidence-matrix.ncl` parser extracted with zero duplication; `src/capability_qualification/matrix.rs` re-exports `Entry`, `entries`, and `entry` while keeping `scenario_entry` and `assert_scenario_bound` |
| `src/hardening_core/` (7 files: `mod.rs`, `tests/{mod,bounds,checks,controls,gates,receipts}.rs`) | `crates/molten-service-hardening-shell/src/hardening_core/` | Moved cleanly (`src/hardening_core/` removed); imports `proofs` and `trace_core` from `molten_evidence_cluster_shell`, keeps `crate::evidence_matrix` internal; re-exported in `src/lib.rs` via `pub use molten_service_hardening_shell::hardening_core;` |

Registration: `molten-service-hardening-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `workspaceCrateOverrides` root-source binding for `tests/evidence-matrix.ncl`, `packages.molten-service-hardening-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #21: `crates/molten-runtime-policy-shell` (Wave 46)

Wave 46 extracted the twenty-first vertical shell crate, `crates/molten-runtime-policy-shell/` (`molten-runtime-policy-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/remediator/{mod,metrics,plan,surfaces,types}.rs`, pure unit tests from `src/remediator/tests.rs` (6 files; ledger artifact-kind integration test kept in `src/remediator_tests.rs`) | `crates/molten-runtime-policy-shell/src/remediator/{mod,metrics,plan,surfaces,types,tests}.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-runtime-policy-shell` depending only on `molten-coordination-core`, `molten-evidence-cluster-shell`, `molten-evidence-proof-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-service-fsm-core`, `preserves`, `redb`, `serde`, and `serde_json` (dev-only `hegeltest`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); `src/remediator/` removed; re-exported in `src/lib.rs` via `pub use molten_runtime_policy_shell::remediator;` |
| `src/quorum/{mod,durable,golden}.rs`, pure facade/screen/Redb tests from `src/quorum/tests.rs` (4 files; ledger/catalog/MCP classification tests kept in `src/quorum_tests.rs`) | `crates/molten-runtime-policy-shell/src/quorum/{mod,durable,golden,tests}.rs` | Moved cleanly (`src/quorum/` removed); keeps `TextCommandScreen`, serde `ClusterConsensusConfig`, Redb persistence, and pre-extraction golden tests in the crate; re-exported in `src/lib.rs` via `pub use molten_runtime_policy_shell::quorum;` |
| `src/watchdog/mod.rs`, pure facade ref/denial tests from `src/watchdog/tests.rs` (2 files; ledger/catalog/MCP and cross-module link tests kept in `src/watchdog_tests.rs`) | `crates/molten-runtime-policy-shell/src/watchdog/{mod,tests}.rs` | Moved cleanly (`src/watchdog/` removed); re-exported in `src/lib.rs` via `pub use molten_runtime_policy_shell::watchdog;` |
| `src/lineage_meta/{mod,tests}.rs`, `src/lineage_meta/tests/{binding,parity,profiles}.rs`, pure test + helpers from `src/lineage_meta/tests/evaluation.rs` (6 files; ledger artifact-kind integration tests kept in `src/lineage_meta/tests/evaluation.rs`) | `crates/molten-runtime-policy-shell/src/lineage_meta/{mod,tests}.rs`, `crates/molten-runtime-policy-shell/src/lineage_meta/tests/{binding,evaluation,parity,profiles}.rs` | Moved cleanly; imports `proofs` from `molten_evidence_cluster_shell::proofs`; re-exported in `src/lib.rs` via `pub use molten_runtime_policy_shell::lineage_meta;` |
| `src/node_profile_config_core/mod.rs`, pure local-default test from `src/node_profile_config_core/tests.rs` (2 files; `kernel`-coupled node-config and golden parity tests kept in `src/node_profile_config_core/tests.rs`) | `crates/molten-runtime-policy-shell/src/node_profile_config_core/{mod,tests}.rs` | Moved cleanly; re-exported in `src/lib.rs` via `pub use molten_runtime_policy_shell::node_profile_config_core;` |

Registration: `molten-runtime-policy-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-runtime-policy-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #22: `crates/molten-compute-capacity` (Wave 47)

Wave 47 extracted the twenty-second vertical shell crate, `crates/molten-compute-capacity/` (`molten-compute-capacity`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/compute_capacity/` (all 20 files: `mod.rs`, `canonical.rs`, `canonical/{allocations,enums,offers,readbacks,tests}.rs`, `canonical/tests/{accepted,denials}.rs`, `persistence.rs`, `persistence/codec.rs`, `ports.rs`, `shell.rs`, `shell/reconciliation.rs`, `fixture/{tests,overlap}.rs`, `tests.rs`, `tests/{authority,reconciliation,reopen}.rs`) | `crates/molten-compute-capacity/src/` (`lib.rs`, `canonical*`, `persistence*`, `ports.rs`, `shell*`, `fixture*`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-compute-capacity` depending only on `molten-core`, `molten-local-materialization`, `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, and `redb` (dev-only `serde_json`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); `src/compute_capacity/` removed completely; re-exported in `src/lib.rs` via `pub use molten_compute_capacity as compute_capacity;` |

Registration: `molten-compute-capacity` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-compute-capacity`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #23: `crates/molten-fabric-crypto-identity` (Wave 48)

Wave 48 extracted the twenty-third vertical shell crate, `crates/molten-fabric-crypto-identity/` (`molten-fabric-crypto-identity`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/fabric_crypto_identity/` (all 28 files: `mod.rs`, `artifact_auth/{mod,operational}.rs`, `artifact_auth/operational/{checks,receipt}.rs`, `canonical.rs`, `canonical/{records,status}.rs`, `file/adapter/{mod,checks,records,revocation,rotation,signing,types}.rs`, `integration.rs`, `tpm2.rs`, `tpm2/{process,tests}.rs`, `tpm2/tests/{fixture,sealed}.rs`, `tests.rs`, `tests/{artifactauth,concurrency,production,receipts,revocation,status}.rs`) | `crates/molten-fabric-crypto-identity/src/` (`lib.rs`, `artifact_auth*`, `canonical*`, `file/adapter/*`, `integration.rs`, `tpm2*`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-fabric-crypto-identity` depending only on `artifact-auth-core`, `artifact-auth-ed25519`, `bounded-exec`, `iroh`, `molten-core`, `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, `serde`, and `serde_json` (dev-only `molten-node-host/test-seams`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Redb); `src/fabric_crypto_identity/` removed completely; re-exported in `src/lib.rs` via `pub use molten_fabric_crypto_identity as fabric_crypto_identity;` |

Registration: `molten-fabric-crypto-identity` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-fabric-crypto-identity`, `tpm2SealedIdentity`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override and `moltenFabricCryptoIdentityTestBinaries`), `nix/tpm2-identity.nix`, `config/testing/ignored-tests.toml`, `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #24: `crates/molten-world-head` (Wave 51)

Wave 51 extracted the twenty-fourth vertical shell crate, `crates/molten-world-head/` (`molten-world-head`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_head/` (all 16 files: `mod.rs`, `ports.rs`, `records.rs`, `records/{claim,encoding}.rs`, `service.rs`, `service/{admission,execute,receipts}.rs`, `signing.rs`, `store.rs`, `tests.rs`, `tests/{conflicts,lifecycle,schemas,support}.rs`) | `crates/molten-world-head/src/` (`lib.rs`, `ports.rs`, `records*`, `service*`, `signing.rs`, `store.rs`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-world-head` depending only on `artifact-auth-core`, `artifact-auth-ed25519`, `blake3`, `iroh`, `molten-core`, `molten-fabric-crypto-identity`, `molten-node-host`, `molten-preserves-shell`, `preserves`, and `redb` (dev-only `cap-std`, `cap-tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, or Hyper); `WITNESS_HIGHEST` and `WITNESS_REQUIRED` table definitions live in `molten_world_head::store` and are re-exported by `crates/molten-world-witness/src/store.rs` to break the store cycle without duplication; `src/world_head/` removed completely; re-exported in `src/lib.rs` via `pub use molten_world_head as world_head;` |

Registration: `molten-world-head` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-head`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #25: `crates/molten-world-promotion` (Wave 52)

Wave 52 extracted the twenty-fifth vertical shell crate, `crates/molten-world-promotion/` (`molten-world-promotion`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_promotion/` (all 30 files: `mod.rs`, `ports.rs`, `receipts.rs`, `service.rs`, `current/{mod,grant}.rs`, `currenttests.rs`, `material/mod.rs`, `operator/mod.rs`, `records/{mod,grant,identity,material,persistence}.rs`, `recovery/mod.rs`, `store/{mod,outbox,transaction}.rs`, `tests.rs`, `tests/{grants,service,support,wire}.rs`, `tests/service/{atomic,authority,dispatch,fakes,grants,identity,persistence}.rs`) | `crates/molten-world-promotion/src/` (`lib.rs`, `ports.rs`, `receipts.rs`, `service.rs`, `current/*`, `currenttests.rs`, `material/*`, `operator/*`, `records/*`, `recovery/*`, `store/*`, `tests*`); 2 playback-coupled effect-log parity tests moved to `src/playback/tests/worldpromotion.rs` | Moved into `#![forbid(unsafe_code)]` crate `molten-world-promotion` depending only on `blake3`, `ed25519-dalek`, `molten-core`, `molten-node-host`, `molten-preserves-shell`, `molten-world-head`, `preserves`, `redb`, `serde`, `serde_json`, and `transactional-reconciliation-core` (dev-only `cap-std`, `cap-tempfile`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, or Hyper); `src/world_promotion/` removed completely; re-exported in `src/lib.rs` via `pub use molten_world_promotion as world_promotion;` |

Registration: `molten-world-promotion` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-promotion`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/policy-and-docs.nix` (`world-promotion-dependency-identity`), `config/capability-report/capabilities.json`, `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #26: `crates/molten-actions` (Wave 53)

Wave 53 extracted the twenty-sixth vertical shell crate, `crates/molten-actions/` (`molten-actions`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/actions/` (all 10 files: `mod.rs`, `admission.rs`, `codec.rs`, `types.rs`, `tests/{mod,bundles,chaos,handles,manifests,security}.rs`) | `crates/molten-actions/src/` (`lib.rs`, `admission.rs`, `codec.rs`, `types.rs`, `tests/{mod,bundles,chaos,handles,manifests,security}.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-actions` depending only on `molten-capability-authority-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (dev-only `hegeltest`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, or Hyper); `authority_kernel_failure` moved to `molten_actions::types` and re-exported by `src/authority/mod.rs` to break the cycle with zero duplication; `src/actions/` removed completely; re-exported in `src/lib.rs` via `pub use molten_actions as actions;` |

Registration: `molten-actions` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-actions`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `crates/molten-runtime-support/src/ast_grep_runtime_authority_core/catalog.rs`, `crates/molten-runtime-policy-shell/src/remediator/surfaces.rs`, `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #27: `crates/molten-capabilities-shell` (Wave 54)

Wave 54 extracted the twenty-seventh vertical shell crate, `crates/molten-capabilities-shell/` (`molten-capabilities-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/capability/` (all 6 files: `mod.rs`, `tokens.rs`, `tokens/tests.rs`, `claim/authority.rs`, `claim/authority/tests.rs`, `claim/authority/binding/tests.rs`) | `crates/molten-capabilities-shell/src/` (`lib.rs`, `tokens.rs`, `tokens/tests.rs`, `claim/authority.rs`, `claim/authority/tests.rs`, `claim/authority/binding/tests.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-capabilities-shell` depending only on `molten-actions`, `molten-capability-authority-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (dev-only `hegeltest`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, or Hyper); `src/capability/` removed completely; re-exported in `src/lib.rs` via `pub use molten_capabilities_shell as capabilities_core;` |

Registration: `molten-capabilities-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-capabilities-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #28: `crates/molten-authority-shell` (Wave 55)

Wave 55 extracted the twenty-eighth vertical shell crate (the 50th `crates/molten-*` crate), `crates/molten-authority-shell/` (`molten-authority-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/authority/` (all 11 files: `mod.rs`, `nominal.rs`, `parity/{mod,authority,capability,effects}.rs`, `tests/{mod,admission,core,currentness,properties}.rs`) | `crates/molten-authority-shell/src/` (`lib.rs`, `nominal.rs`, `parity/{mod,authority,capability,effects}.rs`, `tests/{mod,admission,core,currentness,properties}.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-authority-shell` depending only on `molten-actions`, `molten-capability-authority-core`, `molten-dataspace-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (dev-only `hegeltest` and `molten-capabilities-shell`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Redb, Tokio, or Hyper); `src/authority/` removed completely; re-exported in `src/lib.rs` via `pub use molten_authority_shell as delegation;` |

Registration: `molten-authority-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-authority-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #29: `crates/molten-engine-shell` (Wave 56)

Wave 56 extracted the twenty-ninth vertical shell crate (the 51st `crates/molten-*` crate), `crates/molten-engine-shell/` (`molten-engine-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/engine/` (all 29 files: `mod.rs`, `parity.rs`, `values.rs`, `admission/mod.rs`, `boundary/error.rs`, `bridge/mod.rs`, `config/mod.rs`, `dataspace/{mod,routing,syndicate,tests}.rs`, `dataspace/cache/{mod,tests}.rs`, `dataspace/syndicate/{assertions,harness,runner}.rs`, `envelope/{mod,tests}.rs`, `execution/mod.rs`, `vat/{mod,distributed,fixtures,helpers,replay,timetravel,types}.rs`, `vat/tests/{mod,fixtures,properties}.rs`) | `crates/molten-engine-shell/src/` (`lib.rs`, `parity.rs`, `values.rs`, `admission/mod.rs`, `boundary/error.rs`, `bridge/mod.rs`, `config/mod.rs`, `dataspace/`, `envelope/`, `execution/mod.rs`, `vat/`) | Moved into `#![forbid(unsafe_code)]` crate `molten-engine-shell` depending only on `molten-core`, `molten-dataspace-core`, `molten-node-host`, `molten-preserves-shell`, `molten-runtime-policy-shell`, `preserves`, `serde`, `serde_json`, `syndicate`, `tracing`, and optional `flux-profiler` (dev-only `hegeltest` and `molten-preserves-core`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, or Hyper); broke the 2-line `crate::playback::verify_fixture_value` seam via `run_vat_replay_fixture_with_generic_receipts(...)` with root `src/lib.rs` wrapping `molten::engine::run_vat_replay_fixture()` and preserving golden `vat-replay` parity; `src/engine/` removed completely |

Registration: `molten-engine-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[features]` profiler forwarding, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-engine-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, ast-grep/remediator surface catalogs, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #30: `crates/molten-phases-shell` (Wave 57)

Wave 57 extracted the thirtieth vertical shell crate (the 52nd `crates/molten-*` crate), `crates/molten-phases-shell/` (`molten-phases-shell`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `parts/**/body.rs` `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/phases/` (all 3 files: `mod.rs`, `tests/mod.rs`, `tests/parity.rs`) and `src/proof_trace_core/` (all 4 files: `mod.rs`, `tests/{mod,cases,support}.rs`) | `crates/molten-phases-shell/src/` (`lib.rs`, `phases/{mod.rs,tests/{mod,parity}.rs}`, `proof_trace_core/{mod.rs,tests/{mod,cases,support}.rs}`) | Moved into `#![forbid(unsafe_code)]` crate `molten-phases-shell` depending only on `molten-engine-shell`, `molten-evidence-proof-core`, `molten-node-host`, `molten-preserves-shell`, `molten-service-fsm-core`, and `preserves` (dev-only `molten-preserves-core`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, or Hyper); `src/phases/` and `src/proof_trace_core/` removed completely; re-exported in `src/lib.rs` via `pub use molten_phases_shell::phases;` and `pub use molten_phases_shell::proof_trace_core;` |

Registration: `molten-phases-shell` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-phases-shell`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #31: `crates/molten-fabric-time` (Wave 58)

Wave 58 extracted the thirty-first vertical shell crate (the 53rd `crates/molten-*` crate), `crates/molten-fabric-time/` (`molten-fabric-time`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/fabric_time/` (all 40 files: `mod.rs`, `adapters.rs`, `parts/adapters/p00{0,1,2,3}/body.rs`, `canonical.rs`, `canonical/{entropy,events,parse,readback,records,runnable}.rs`, `capacity/{mod,tests}.rs`, `fixture.rs`, `fixture/{entropy,helpers,retention,runner,scenarios}.rs`, `history/mod.rs`, `ports.rs`, `shell.rs`, `shell/{owned,reservation}.rs`, `tests.rs`, `tests/{capacity,deadlines,entropyevidence,fixtures,properties,replay,scheduler}.rs`, `tests/adapters/{capacity,fencing,harness,mod,receiver,retention}.rs`) | `crates/molten-fabric-time/src/` (`lib.rs`, `adapters.rs`, `parts/adapters/p00{0,1,2,3}/body.rs`, `canonical*`, `capacity/`, `fixture*`, `history/mod.rs`, `ports.rs`, `shell*`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-fabric-time` depending only on `molten-core`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-transport-fabric`, and `preserves` (dev-only `blake3` and `hegeltest`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, Iroh, or Redb); broke the 2-line `crate::system_extension::{Dispatcher, SystemExtensionExecutor}` seam via `TimeHostDescriptor` in `crates/molten-fabric-time/src/shell.rs` with root `src/lib.rs` implementing `TimeHostDescriptor for crate::system_extension::Dispatcher<E>` and re-exporting `molten_fabric_time::*` under `pub mod fabric_time`; `src/fabric_time/` removed completely |

Registration: `molten-fabric-time` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-fabric-time`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/core.nix` (`fabric-port-boundaries`), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #32: `crates/molten-fabric-membership` (Wave 59)

Wave 59 extracted the thirty-second vertical shell crate (the 54th `crates/molten-*` crate), `crates/molten-fabric-membership/` (`molten-fabric-membership`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/fabric_membership/` (all 27 files: `mod.rs`, `adapters.rs`, `canonical.rs`, `canonical/{encoding,outcomes,ports,records}.rs`, `persistence.rs`, `persistence/{codec,memory,protocol,store}.rs`, `persistence/codec/{encoding,reconciliation}.rs`, `ports.rs`, `shell.rs`, `tests.rs`, `tests/core/{doubles,fixtures,mod,persistence,smoke}.rs`, `tests/recovery/{cases,clearance,compat,fencing,mod}.rs`) | `crates/molten-fabric-membership/src/` (`lib.rs`, `adapters.rs`, `canonical*`, `persistence*`, `ports.rs`, `shell.rs`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-fabric-membership` depending only on `molten-core`, `molten-local-materialization`, `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, and `redb` (dev-only `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the 2-line `crate::system_extension::{Dispatcher, SystemExtensionExecutor}` seam via `MembershipHostDescriptor` in `crates/molten-fabric-membership/src/canonical/ports.rs` with root `src/lib.rs` implementing `MembershipHostDescriptor for crate::system_extension::Dispatcher<E>` and re-exporting `molten_fabric_membership::*` under `pub mod fabric_membership`; `src/fabric_membership/` removed completely |

Registration: `molten-fabric-membership` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-fabric-membership`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/core.nix` (`fabric-port-boundaries`), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #33: `crates/molten-fabric-transport` (Wave 60)

Wave 60 extracted the thirty-third vertical shell crate (the 55th `crates/molten-*` crate), `crates/molten-fabric-transport/` (`molten-fabric-transport`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/fabric_transport/` (all 49 files: `mod.rs`, `adapters.rs`, `address/mod.rs`, `canonical.rs`, `canonical/{encoding,records}.rs`, `consumer.rs`, `cross_process/**`, `parts/adapters/**`, `ports.rs`, `shell.rs`, `tests*`) | `crates/molten-fabric-transport/src/` (`lib.rs`, `adapters.rs`, `address/mod.rs`, `canonical*`, `consumer.rs`, `cross_process/**`, `parts/adapters/**`, `ports.rs`, `shell.rs`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-fabric-transport` depending only on `blake3`, `iroh`, `molten-core`, `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, `serde`, and `tokio` (dev-only `hegeltest` and `serde_json`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, or Redb); broke the `crate::system_extension::{Dispatcher, SystemExtensionExecutor}` seam via `TransportHostDescriptor` in `crates/molten-fabric-transport/src/canonical/encoding.rs` and `TransportEffectOutput` / `route_effect` on `RegisteredTransportEffectPort` and `Registered`, with root `src/lib.rs` implementing `TransportHostDescriptor` for `crate::system_extension::Dispatcher<E>` and `crate::system_extension::FabricEffectPort` for both effect port types and re-exporting `molten_fabric_transport::*` under `pub mod fabric_transport`; gated root test-only helpers behind `test-fixtures` (stripped for non-test Nix derivations); `src/fabric_transport/` removed completely |

Registration: `molten-fabric-transport` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[dev-dependencies]` with `test-fixtures`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `workspaceCrateOverrides` stripping `test-fixtures`, `packages.molten-fabric-transport`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` + `test-fixtures` override), `nix/checks/core.nix` (`fabric-port-boundaries`), `license-policy.tsv`, `config/testing/ignored-tests.toml`, `config/capability-report/capabilities.json`, `cairn-policy/`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #34: `crates/molten-fabric-durability` (Wave 61)

Wave 61 extracted the thirty-fourth vertical shell crate (the 56th `crates/molten-*` crate), `crates/molten-fabric-durability/` (`molten-fabric-durability`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/fabric_durability/` (all 23 files: `mod.rs`, `adapters.rs`, `canonical.rs`, `canonical/{encode,model}.rs`, `parts/adapters/codec/{driver,logcodec,publish,simulated,wire}.rs`, `parts/adapters/redb/{persist,reconcile,reopen,storage,types}.rs`, `ports.rs`, `shell.rs`, `tests/{faults,live,mod,publication,restore,retirement}.rs`) | `crates/molten-fabric-durability/src/` (`lib.rs`, `adapters.rs`, `canonical*`, `parts/adapters/**`, `ports.rs`, `shell.rs`, `tests/*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-fabric-durability` depending only on `blake3`, `cap-fs-ext`, `cap-std`, `durable-file-publication`, `molten-core`, `molten-local-materialization`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, and `redb` (dev-only `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the `crate::system_extension::{Dispatcher, SystemExtensionExecutor, FabricEffectPort}` seam via `DurabilityHostDescriptor` in `crates/molten-fabric-durability/src/canonical/encode.rs` and `DurableEffectOutput` / `route_effect` on `RegisteredDurableEffectPort`, with root `src/lib.rs` implementing `DurabilityHostDescriptor` for `crate::system_extension::Dispatcher<E>` and `crate::system_extension::FabricEffectPort` for `RegisteredDurableEffectPort<A>` and re-exporting `molten_fabric_durability::*` under `pub mod fabric_durability`; gated root test-only fixtures (`FaultDisk`, `profile`, `descriptor`) behind `test-fixtures` (stripped for non-test Nix derivations); added compile-time determinism Clippy lint ratchets in `crates/molten-fabric-durability/clippy.toml` and `crates/molten-fabric-time/clippy.toml`; `src/fabric_durability/` removed completely |

Registration: `molten-fabric-durability` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[dev-dependencies]` with `test-fixtures`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `workspaceCrateOverrides` stripping `test-fixtures`, `packages.molten-fabric-durability`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` + `test-fixtures` override), `nix/checks/core.nix` (`fabric-port-boundaries`), `license-policy.tsv`, `config/capability-report/capabilities.json`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #35: `crates/molten-world-witness` (Wave 62)

Wave 62 extracted the thirty-fifth vertical shell crate (the 57th `crates/molten-*` crate, completing the entire `molten-world-*` crate family), `crates/molten-world-witness/` (`molten-world-witness`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_witness/` (all 41 files: `mod.rs`, `authority.rs`, `authority/{invocation,replay,state,verify,wire}.rs`, `lifecycle.rs`, `lifecycle/{adapters,current,durable,effects,local,reserve,shell}.rs`, `lifecycle/durable/receipt.rs`, `provider.rs`, `provider/{inclusion,normalize,ordinal,process,projection,recovery,types}.rs`, `provider/tests/{mod,supersession}.rs`, `records.rs`, `records/{receipt,tests,wire}.rs`, `recovery.rs`, `recovery/{binding,classification,resume}.rs`, `store.rs`, `store/{complete,finalize,read}.rs`, `tests/{consumer,external,mod}.rs`) | `crates/molten-world-witness/src/` (`lib.rs`, `authority*`, `lifecycle*`, `provider*`, `records*`, `recovery*`, `store*`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-world-witness` depending only on `artifact-auth-core`, `artifact-auth-ed25519`, `basalt`, `blake3`, `durable-authority-state-redb`, `ed25519-dalek`, `molten-core`, `molten-fabric-time`, `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `molten-world-head`, `preserves`, `redb`, `release-channel-index`, `release-channel-witness`, `replay-ledger-core`, `revocation-view-core`, `serde`, `serde_json`, and `transactional-reconciliation-core` (dev-only `cap-std`, `cap-tempfile`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); `src/world_witness/` removed completely and re-exported in `src/lib.rs` via `pub use molten_world_witness as world_witness;`; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-world-witness/clippy.toml`, `crates/molten-world-head/clippy.toml`, and `crates/molten-world-verification/clippy.toml` |

Registration: `molten-world-witness` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-witness`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #36: `crates/molten-coordination-delivery` (Wave 63)

Wave 63 extracted the thirty-sixth vertical shell crate (the 58th `crates/molten-*` crate), `crates/molten-coordination-delivery/` (`molten-coordination-delivery`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/coordination_delivery/` (all 15 files: `mod.rs`, `host.rs`, `ports.rs`, `records.rs`, `service.rs`, `simulation.rs`, `store.rs`, `tests/{local,mod,multiprocess,simulation,support,uncertain}.rs`, `tests/contracts/{profile,records}.rs`) | `crates/molten-coordination-delivery/src/` (`lib.rs`, `host.rs`, `ports.rs`, `records.rs`, `service.rs`, `simulation.rs`, `store.rs`, `tests/*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-coordination-delivery` depending only on `blake3`, `molten-core`, `molten-node-host`, `molten-preserves-shell`, `preserves`, `redb`, and `serde_json` (dev-only `cap-std`, `cap-tempfile`, `serde`, `tempfile`; zero dependency on root `molten`, `molten-transport-fabric`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the single `crate::system_extension::AdmittedManifest` reference in `host.rs` via minimal read-only trait seam `AdmittedManifestRef` implemented for `crate::system_extension::AdmittedManifest` in root `src/lib.rs`; exposed `store::{CommitAdapter, CommitArgs, CommitEngine, CommitKind, CommitSpec}` publicly for `src/addressable_actor/store.rs`; `src/coordination_delivery/` removed completely and re-exported in `src/lib.rs` via `pub use molten_coordination_delivery as coordination_delivery;`; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-coordination-delivery/clippy.toml`, `crates/molten-coordination-core/clippy.toml`, `crates/molten-raft-core/clippy.toml`, and `crates/molten-dataspace-core/clippy.toml` |

Registration: `molten-coordination-delivery` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-coordination-delivery`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/policy-and-docs.nix` (`coordination-delivery-profile`), `license-policy.tsv`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #37: `crates/molten-world-snapshot` (Wave 64)

Wave 64 extracted the thirty-seventh vertical shell crate (the 59th `crates/molten-*` crate), `crates/molten-world-snapshot/` (`molten-world-snapshot`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Old path | New crate / path | Disposition |
| --- | --- | --- |
| `src/world_snapshot/` (all 25 files: `mod.rs`, `chaoscontrol.rs`, `chaoscontrol/projection.rs`, `local.rs`, `local/{admission,profile,runtime}.rs`, `local/runtime/readback.rs`, `ports.rs`, `records.rs`, `records/codec.rs`, `service.rs`, `service/validation.rs`, `vm/{mod,cohort,helpers,plan}.rs`, `tests/{mod,local,logical}.rs`, `tests/local/fixture.rs`, `tests/external/{mod,clone,restore,support}.rs`) | `crates/molten-world-snapshot/src/` (`lib.rs`, `chaoscontrol*`, `local*`, `ports.rs`, `records*`, `service*`, `vm/*`, `tests/*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-world-snapshot` depending only on `blake3`, `chaoscontrol-snapshot-descriptor`, `ed25519-dalek`, `hex`, `molten-core`, `molten-engine-shell`, `molten-local-materialization`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `molten-world-witness`, `preserves`, `redb`, `serde`, `serde_json`, and optional `vm-cohort-core` behind `world-snapshot-vm-cohort` (dev-only `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); `src/world_snapshot/` removed completely and re-exported in `src/lib.rs` via `pub use molten_world_snapshot as world_snapshot;`; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-world-snapshot/clippy.toml`, `crates/molten-world-commit-merge/clippy.toml`, `crates/molten-world-ops/clippy.toml`, and `crates/molten-world-promotion/clippy.toml` (completing 7/7 `molten-world-*` crate determinism ratchets) |

Registration: `molten-world-snapshot` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[features] world-snapshot-vm-cohort`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-snapshot`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/octet-cairn.nix` (`worldSnapshotOctetWorkspace`), `license-policy.tsv`, `config/capability-report/capabilities.json`, all 20 `unit2nix` build plans (normalized `/workspace` paths, zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #38: `crates/molten-octet` (Wave 65 — 60th Workspace Crate Milestone)

Wave 65 extracted the thirty-eighth vertical shell crate (the 60th `crates/molten-*` workspace crate), `crates/molten-octet/` (`molten-octet`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/octet/` (all 23 files: `gate.rs`, `gate/mod.rs`, `gate/core/{mod,baseline,baseline_records,models,operations,scope,types}.rs`, `gate/validation/{mod,closure,corpus,findings,receipts,source_gate,workspace}.rs`, `gate/tests/{mod,baseline,corpus,denials,strict_profile}.rs`, `parts/gate/{p002,p009}/body.rs`) | `crates/molten-octet/src/` (`lib.rs`, `gate/*`, `parts/gate/{p002,p009}/body.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-octet` depending only on `blake3`, `cap-std`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `preserves`, `serde`, `serde_json`, and `toml` (zero dependency on root `molten`, Redb, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the single `crate::journal::import_artifact` coupling via minimal `OctetArtifactLedger` trait seam (`import_octet_artifacts_to_ledger_with`) implemented in root `src/lib.rs` (`pub mod quality` facade + `pub use molten_octet as octet;`) so all external callers remain 100% compatible; removed `src/octet/` completely; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-octet/clippy.toml`, `crates/molten-composition-core/clippy.toml`, `crates/molten-capability-authority-core/clippy.toml`, and `crates/molten-evidence-proof-core/clippy.toml` |

Registration: `molten-octet` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[features] test-fixtures`, `[dependencies]`, `[dev-dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `workspaceCrateOverrides`, `packages.molten-octet`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams`/`test-fixtures` override), `nix/checks/core.nix` + `scripts/check-test-fixture-callers.sh`, `nix/startup-octet-cohort.nix`, `license-policy.tsv`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #39: `crates/molten-playback` (Wave 66 — 61st Workspace Crate)

Wave 66 extracted the thirty-ninth vertical shell crate (the 61st `crates/molten-*` workspace crate), `crates/molten-playback/` (`molten-playback`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/playback/` (all 25 files: `mod.rs`, `coverage.rs`, `diagnostics.rs`, `divergence.rs`, `effectlog.rs`, `explain.rs`, `fields.rs`, `fixture.rs`, `freshness.rs`, `index.rs`, `journal.rs`, `parts.rs`, `prefix.rs`, `receipts.rs`, `rollup.rs`, `summary.rs`, `types.rs`, `tests/{mod,compare,coverage,effectlog,fixture,freshness,multiturn,worldpromotion}.rs`) | `crates/molten-playback/src/` (`lib.rs`, `coverage.rs`, `diagnostics.rs`, `divergence.rs`, `effectlog.rs`, `explain.rs`, `fields.rs`, `fixture.rs`, `freshness.rs`, `index.rs`, `journal.rs`, `parts.rs`, `prefix.rs`, `receipts.rs`, `rollup.rs`, `summary.rs`, `types.rs`, `tests/*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-playback` depending only on `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (dev-only `blake3`, `cap-std`, `cap-tempfile`, `hegeltest`, `molten-core`, `molten-engine-shell`, `molten-world-head`, `molten-world-promotion`; zero dependency on root `molten`, Redb, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the single `crate::blocks` coupling via minimal `PlaybackChunkStore` trait seam (`replay_snapshot_manifest_bundle_with`) implemented against `crate::blocks` in root `src/lib.rs` (`pub mod playback` facade) so all external callers remain 100% compatible; removed `src/playback/` completely; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-playback/clippy.toml`, `crates/molten-catalog-upgrades-core/clippy.toml`, `crates/molten-fastpath-core/clippy.toml`, and `crates/molten-job-dag-core/clippy.toml` |

Registration: `molten-playback` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-playback`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #40: `crates/molten-artifacts` (Wave 67 — 62nd Workspace Crate)

Wave 67 extracted the fortieth vertical shell crate (the 62nd `crates/molten-*` workspace crate), `crates/molten-artifacts/` (`molten-artifacts`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/artifacts/` (all 26 files: `mod.rs`, `core/{mod,codec,identity,install,install_receipts,storage,types}.rs`, `parts/mod/p017/body.rs`, `registry/{mod,graph,impact,receipts,records,views}.rs`, `release/{mod,checks,edges,pointers,snapshots,validation}.rs`, `tests/{mod,identity,releases,support,views_and_graph}.rs`) | `crates/molten-artifacts/src/` (`lib.rs`, `core/{mod,chunk_store,codec,identity,install,install_receipts,storage,types}.rs`, `parts/mod/p017/body.rs`, `registry/*`, `release/*`, `tests/*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-artifacts` depending only on `molten-local-materialization`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `preserves`, and `redb` (dev-only `hegeltest`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the `crate::blocks` chunk-store coupling via minimal `ArtifactChunkStore` port trait (`put_bytes_with_root`, `read_object_with_root`) wired to `crate::blocks` in root `src/lib.rs` (`pub mod objects` facade + real blocks/inventory root integration tests) so all external callers keep 100% unchanged public signatures; removed `src/artifacts/` completely; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-artifacts/clippy.toml`, `crates/molten-profile-config-core/clippy.toml`, `crates/molten-protocol-cluster-core/clippy.toml`, `crates/molten-protocol-session-core/clippy.toml`, `crates/molten-retention-core/clippy.toml`, and `crates/molten-resources-core/clippy.toml` |

Registration: `molten-artifacts` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-artifacts`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `nix/checks/core.nix` (`cap-std-store-authority` path), `license-policy.tsv`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #41: `crates/molten-world-replay` (Wave 68 — 63rd Workspace Crate, Completing the `molten-world-*` Family)

Wave 68 extracted the forty-first vertical shell crate (the 63rd `crates/molten-*` workspace crate, completing the entire `molten-world-*` crate family), `crates/molten-world-replay/` (`molten-world-replay`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/world_replay/` (all 25 files: `mod.rs`, `adapters.rs`, `boundary/{mod,sealed,sources}.rs`, `ports.rs`, `records.rs`, `records/{receipt,support,value}.rs`, `service.rs`, `service/{export,import,model,run,support,validation}.rs`, `tests.rs`, `tests/{adapters,fixture,import,ports,run,sealed,sealedproperties}.rs`) | `crates/molten-world-replay/src/` (`lib.rs`, `adapters.rs`, `boundary/*`, `ports.rs`, `records*`, `service*`, `tests*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-world-replay` depending only on `blake3`, `molten-core`, `molten-engine-shell`, `molten-node-host`, `molten-preserves-shell`, `molten-world-commit-merge`, `molten-world-snapshot`, and `preserves` (dev-only `hegeltest`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); broke the sole `crate::testbed::parse_repro_bundle` coupling via minimal `SealedReproBundleParser` port trait (`world_replay_sealed_reproduction_member_with`) wired to `crate::testbed` in root `src/lib.rs` (`pub mod world_replay` facade + real testbed/blocks/content-store root integration test) so all external callers keep 100% unchanged public signatures; removed `src/world_replay/` completely; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-world-replay/clippy.toml`, `crates/molten-reliability-model-core/clippy.toml`, `crates/molten-runtime-admission-core/clippy.toml`, `crates/molten-service-fsm-core/clippy.toml`, `crates/molten-vault-core/clippy.toml`, and `crates/molten-wasm-policy-core/clippy.toml` |

Registration: `molten-world-replay` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-world-replay`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, `config/capability-report/capabilities.json`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #42: `crates/molten-dag-sync` (Wave 69 — 64th Workspace Crate, Achieving 100.0% `crates/molten-*-core` Determinism Ratchet Coverage)

Wave 69 extracted the forty-second vertical shell crate (the 64th `crates/molten-*` workspace crate), `crates/molten-dag-sync/` (`molten-dag-sync`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/dag_sync/` (all 15 files: `mod.rs`, `conformance.rs`, `conformance/{adapter,helpers}.rs`, `domain.rs`, `ports.rs`, `records.rs`, `service.rs`, `status.rs`, `tests/{mod,admission,conformance,core,fencing,revocation}.rs`) | `crates/molten-dag-sync/src/` (`lib.rs`, `conformance.rs`, `conformance/*`, `domain.rs`, `ports.rs`, `records.rs`, `service.rs`, `status.rs`, `tests/*`) | Moved into `#![forbid(unsafe_code)]` crate `molten-dag-sync` depending only on `blake3`, `molten-artifacts`, `molten-core`, `molten-fabric-transport`, `molten-job-dag-core`, `molten-node-host`, `molten-preserves-shell`, `molten-transport-fabric`, `preserves`, and `tokio` (zero dependency on root `molten`, Wasmtime, Steel, Nickel, Hyper, or direct `iroh` imports); re-exported directly as `pub use molten_dag_sync as dag_sync;` from root `src/lib.rs` preserving 100% identical public API and `// r[impl ...]` / `// r[verify ...]` markers; removed `src/dag_sync/` completely; added compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-dag-sync/clippy.toml`, `crates/molten-distributed-multinode-core/clippy.toml`, `crates/molten-preserves-core/clippy.toml` (achieving 100.0% `crates/molten-*-core` determinism coverage), `crates/molten-core/clippy.toml`, `crates/molten-actions/clippy.toml`, and `crates/molten-dedupe/clippy.toml` |

Registration: `molten-dag-sync` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-dag-sync`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #43: `crates/molten-descriptor` (Wave 70 — 65th Workspace Crate, Expanding Determinism Ratchets to 46/65 Crates)

Wave 70 extracted the forty-third vertical shell crate (the 65th `crates/molten-*` workspace crate), `crates/molten-descriptor/` (`molten-descriptor`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/descriptor/` (all 5 files: `mod.rs`, `artifacts.rs`, `codec.rs`, `compatibility.rs`, `tests.rs`) | `crates/molten-descriptor/src/` (`lib.rs`, `artifacts.rs`, `codec.rs`, `compatibility.rs`, `tests.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-descriptor` depending only on `molten-artifacts`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, and `preserves` (dev-only `hegeltest`, `molten-local-materialization`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); decoupled registry fingerprint payload reads via `search_registry_by_fingerprint_with_chunk_store` (`ArtifactChunkStore` port) with root `src/lib.rs` (`pub mod descriptor` facade + root integration test) delegating `search_registry_by_fingerprint` to `crate::objects::BlocksArtifactChunkStore` so all external callers keep 100% unchanged public signatures; removed `src/descriptor/` completely; added 7 compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-descriptor/clippy.toml`, `crates/molten-authority-shell/clippy.toml`, `crates/molten-capabilities-shell/clippy.toml`, `crates/molten-compute-capacity/clippy.toml`, `crates/molten-engine-shell/clippy.toml`, `crates/molten-evidence-cluster-shell/clippy.toml`, and `crates/molten-executable-extent/clippy.toml` (pushing workspace determinism coverage from 39/64 to 46/65 crates) |

Registration: `molten-descriptor` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-descriptor`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Phase 2 vertical shell crate extraction #44: `crates/molten-cells` (Wave 71 — 66th Workspace Crate, Expanding Determinism Ratchets to 56/66 Crates)

Wave 71 extracted the forty-fourth vertical shell crate (the 66th `crates/molten-*` workspace crate), `crates/molten-cells/` (`molten-cells`), out of the root `molten` crate with zero dependency on root `molten`, zero new third-party crates in `Cargo.lock`, zero `include!()` shards, and zero `compat_module!` aliases:

| Previous path in root `molten` | Owning workspace crate | Boundary notes |
| --- | --- | --- |
| `src/cells/` (all 16 files: `mod.rs`, `codec.rs`, `effects.rs`, `get.rs`, `inputs.rs`, `lazy.rs`, `migrate.rs`, `payload.rs`, `put.rs`, `receipts.rs`, `recipes.rs`, `types.rs`, and `tests/{mod,admission,roundtrip,support}.rs`) | `crates/molten-cells/src/` (`lib.rs`, `codec.rs`, `effects.rs`, `get.rs`, `inputs.rs`, `lazy.rs`, `migrate.rs`, `payload.rs`, `put.rs`, `receipts.rs`, `recipes.rs`, `types.rs`, and `tests/{mod,admission,roundtrip,support}.rs`) | Moved into `#![forbid(unsafe_code)]` crate `molten-cells` depending only on `molten-actions`, `molten-descriptor`, `molten-node-host`, `molten-preserves-core`, `molten-preserves-shell`, `preserves`, and `redb` (dev-only `hegeltest`, `tempfile`; zero dependency on root `molten`, Wasmtime, Steel, Nickel, Tokio, Hyper, or Iroh); eliminated the pre-existing `#[allow(clippy::owned_cow)]` in `codec.rs`; decoupled large-value chunk persistence via `CellChunkStore` (`put_value_with_chunk_store`, `get_value_with_chunk_store`, `get_value_with_schema_compatibility_and_chunk_store`, `get_value_with_migration_and_chunk_store`, `migrate_value_with_chunk_store`, `verify_ref_with_chunk_store`, exercised in-crate with `InMemoryCellChunkStore`) with root `src/lib.rs` (`pub mod cells` facade + root integration test) delegating to `crate::blocks` so all external callers keep 100% unchanged public signatures; removed `src/cells/` completely; added 10 compile-time determinism Clippy lint ratchets (`HashMap`, `HashSet`, `SystemTime::now`, `Instant::now`, `read_dir`) in `crates/molten-cells/clippy.toml`, `crates/molten-fabric-crypto-identity/clippy.toml`, `crates/molten-fabric-execution/clippy.toml`, `crates/molten-fabric-membership/clippy.toml`, `crates/molten-launch-peering/clippy.toml`, `crates/molten-phases-shell/clippy.toml`, `crates/molten-raft-runtime/clippy.toml`, `crates/molten-release-policy/clippy.toml`, `crates/molten-runtime-policy-shell/clippy.toml`, and `crates/molten-service-hardening-shell/clippy.toml` (pushing workspace determinism coverage from 46/65 to 56/66 crates) |

Registration: `molten-cells` is registered in root `Cargo.toml` (`[workspace.metadata.octet] default_scope`, `[dependencies]`, `[profile.release.package]`), `flake.nix` (`moltenOwnedCrates`, `packages.molten-cells`), `nix/checks/common.nix` (`moltenRootTestBinaries` single-copy `test-seams` override), `license-policy.tsv`, `crates/molten-runtime-policy-shell/src/remediator/surfaces.rs`, all 20 `unit2nix` build plans (+ 17 `.inputs.b3` digests normalized to `/workspace` with zero host-home leaks), and `docs/`.

## Validation paths

Focused checks for this boundary slice:

```sh
cargo test -p molten-core
cargo test -p molten-core --no-default-features --features executable-extents
cargo check -p molten-core --no-default-features
nix build .#checks.x86_64-linux.molten-core-no-std
cargo test -p molten-raft-core -p molten-fastpath-core -p molten-reliability-model-core -p molten-wasm-policy-core -p molten-composition-core -p molten-runtime-admission-core
cargo test -p molten-preserves-core -p molten-capability-authority-core -p molten-protocol-session-core -p molten-dataspace-core -p molten-service-fsm-core -p molten-coordination-core -p molten-retention-core -p molten-evidence-proof-core -p molten-resources-core -p molten-job-dag-core -p molten-catalog-upgrades-core
cargo nextest run --workspace --profile no-std-kernels
cargo test -p molten-node-host --lib convert
scripts/no-std-kernel-plans.sh --check
nix build .#checks.x86_64-linux.molten-raft-core-no-std
nix build .#checks.x86_64-linux.molten-fastpath-core-no-std
nix build .#checks.x86_64-linux.molten-reliability-model-core-no-std
nix build .#checks.x86_64-linux.molten-wasm-policy-core-no-std
nix build .#checks.x86_64-linux.molten-composition-core-no-std
nix build .#checks.x86_64-linux.molten-runtime-admission-core-no-std
nix build .#checks.x86_64-linux.molten-preserves-core-no-std
nix build .#checks.x86_64-linux.molten-capability-authority-core-no-std
nix build .#checks.x86_64-linux.molten-protocol-session-core-no-std
nix build .#checks.x86_64-linux.molten-dataspace-core-no-std
nix build .#checks.x86_64-linux.molten-service-fsm-core-no-std
nix build .#checks.x86_64-linux.molten-coordination-core-no-std
nix build .#checks.x86_64-linux.molten-retention-core-no-std
nix build .#checks.x86_64-linux.molten-evidence-proof-core-no-std
nix build .#checks.x86_64-linux.molten-resources-core-no-std
nix build .#checks.x86_64-linux.molten-job-dag-core-no-std
nix build .#checks.x86_64-linux.molten-catalog-upgrades-core-no-std
nix build .#checks.x86_64-linux.license-boundary
cargo test --lib
cargo test -p molten --lib chunk_store
cargo test -p molten --lib retention
cargo fmt --check
cargo octet check --artifact-dir target/octet
nix build .#checks.x86_64-linux.contract-export-drift-gate
nickel export docs/dependency-boundary-policy/valid.ncl
nickel export docs/stack-evidence-envelope/valid.ncl
```

Negative Nickel fixtures under `docs/dependency-boundary-policy/`, `docs/preserves-boundary-profile/`, and `docs/stack-evidence-envelope/` must fail to export. These checks are evidence for positive and negative contract coverage, not production deployment trust.
