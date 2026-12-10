# Node-state filesystem authority

Molten treats an operator-selected node state directory as one explicit filesystem authority. The host path is accepted only by public CLI or daemon shells; reusable lifecycle, control, ingress, identity, and target-job logic receives `DirectoryRoot` or a narrower derived view.

## Crate ownership

`crates/molten-node-host` owns the shared error type, `DirectoryRoot`, derived node namespaces, typed local-store roots, and their capability filesystem effects. The root `molten` crate re-exports these exact definitions through `molten::failures`, `molten::node_state`, and `molten::local_store`.

CLI parsing, operator presentation, daemon orchestration, service semantics, workload semantics, NixOS validation, test harness orchestration, and release policy remain outside `molten-node-host`. This first extraction does not claim that the complete daemon moved.

## Authority boundary

r[impl molten.node.cap_std_state_root] `DirectoryRoot::open` and `DirectoryRoot::open_existing` are the reviewed ambient bootstrap operations. `open_existing` opens the root's final component through its parent without following a symlink, so the directory it validates is the directory it uses; a root swapped for a symlink is refused rather than followed. The root owns an open `cap_std::fs::Dir`, and clones retain that authority rather than reopening the host path. Renaming or replacing the bootstrap pathname therefore does not redirect later descendant operations.

Publication artifacts are named `.stage.{leaf byte length}.{leaf}.{kind}`; the decimal length fixes where the leaf ends, so no stage or lock of one leaf can match another leaf's prefix (earlier `.{leaf}.stage-…` names could collide, for example `a` and `a.stage-lock`). The `.stage.` prefix is reserved: `RelativePath` rejects any component that starts with it, and publication refuses such a leaf, so an application leaf can never be named like an internal artifact. Staged secret publication holds an exclusive per-leaf `lock` for its whole duration. A holder unlinks that lock file when it settles only if it created the file; a file that already existed at the lock name is reused and never deleted or rewritten. Stage cleanup removes only files whose name is exactly `…{leaf}.stage-{process}-{sequence}` with decimal parts, so it never removes a concurrent writer's active stage, any lock, or any other file under the reserved prefix. Earlier-format `.{leaf}.stage-…` stages are hidden from listings and left in place. `Scope::lock_update` provides a separate per-leaf `update-lock` that read-modify-write updaters, such as cryptographic key revocation, hold across their read and publication.

Compatibility note: the `.stage.` reservation applies to both `RelativePath` and the local-store `Locator`, so every node-state and local-store write, publish, create, rename and remove refuses such a name before any filesystem effect, and node-state listings skip it. Stored application paths in this namespace were never safe to rely on; they are rejected with a "reserved publication-artifact prefix" error, not migrated. Before blocking on a lock file it did not create, a publication or update requires the opened handle to grant no group or other access and to be owned by either the node-state directory's owner or the process's effective owner, and otherwise fails with a `CapabilityUnavailable` failure. Because the node-host crate boundary admits no system-call crate, the effective owner is read from a private owner-only probe created under the reserved prefix and removed at once; a probe name left by a crash is reclaimed and the next name tried. A foreign or permissive file at a lock name therefore cannot stall publication, while a lock left by a crashed writer stays reusable even when that writer does not own the directory.

Public compatibility APIs that still accept `&Path` are imperative shells. They validate the operator input, open one root, and immediately delegate to a root-bearing implementation. Host paths may be returned for diagnostics or legacy display fields, but they do not determine canonical receipt identity.

## Namespaces and locators

r[impl molten.node.cap_std_namespaces] `RelativePath` accepts only bounded relative components and rejects parent traversal, absolute paths, platform prefixes, URI-like locators, empty paths, and components in the reserved `.stage.` publication-artifact prefix before I/O. Fixed namespaces are derived from the open root for:

- identity and persisted secrets;
- ledger and nested artifact, chunk, and delivery stores;
- control inbox, outbox, ingress, idempotency, and service state;
- services, receipts, registry, storage, and other fixed runtime directories.

Directory enumeration is bounded, sorted, and rejects non-UTF-8 names. Enumerated entries bind the exact root, namespace, and subdirectory view that produced them. Reads are bounded, no-follow, and regular-file-only. Writes and removals reject symlinks and non-regular leaves.

## Identity secrets

r[impl molten.node.cap_std_identity_secret] Endpoint secrets are created and loaded through the identity namespace. Unix creation requests owner-only mode. Existing secret leaves are opened without following links; file type, permissions, size, and bytes are observed through the same acquired handle so ambient leaf replacement cannot redirect the read. Receipt evidence binds redacted source metadata and permission decisions, never secret bytes or a host pathname.

r[impl molten.crypto_identity.atomic_key_publication] Secret files are published, never written in place. `Scope::write_new_restricted` (first-boot production keys and the node transport identity) and `Scope::write_restricted` (rotation, revocation markers, reliability authority records) write the payload to an owner-only stage named `.stage.{leaf length}.{leaf}.stage-…` in the destination directory and synchronize it. The stage is then hard-linked to the leaf without replacement, or renamed over it, and the directory is synchronized. A crash leaves the leaf absent, unchanged, or whole; first creation never overwrites an existing key; and a replaced key is owner-only even when the previous file was not. A stage left by an interrupted publication is removed by the next publication of the same leaf and is never read as a key. If removing the stage or synchronizing the directory fails after the leaf changed, the error is an uncertain external outcome. This establishes payload and directory synchronization, not hardware durability. Other writers keep their own semantics: `write_new` still retains partial bytes for ingress reconciliation.

## Control request lifecycle

r[impl molten.node.cap_std_request_lifecycle] Pending requests are represented by `Entry` values returned by the inbox capability. Entries bind their originating root and exact namespace view. Dispatch reopens the logical entry through that namespace, archives through the outbox namespace, and removes through the inbox namespace. The legacy `Path` compatibility API accepts either one normal UTF-8 entry component or the exact diagnostic path under the selected state root's inbox, converts it to an entry identity, and never treats the supplied host path as a deletion target. Wrong-root entries, links, non-regular leaves, malformed names, and stale canonical bindings deny without lexical host-path authorization.

Ingress publication uses `DirectoryRoot::write_new`: it creates a regular leaf without
replacement in an existing capability-owned parent, synchronizes the payload, and
opens that same parent for synchronization. An error retains partial bytes for
reconciliation rather than removing or overwriting uncertain evidence. Local-store
`create_database_file` similarly requires no-replace creation, distinguishing a new
Redb file from an existing empty or repair-requiring database. Existing stores cannot
be reinitialized as fresh delivery history. These mechanics do not prove hardware
durability or authorize a control operation.

## Content-addressed members

Ledger content members (`ledger/content/blake3_<hex>.bin`) and chunk-store members (chunks,
manifests, metadata, Iroh blobs and tickets) are created with
`StorageRoot::publish_content_member`: an absent member goes through a synchronized stage
linked without replacement, so a crash leaves it absent or whole. An existing member whose
bytes are a proper prefix of the expected bytes, including an empty file, is the trace of the
earlier create-truncate-write path losing its data to a power loss; the import or write
replaces it through a synchronized stage renamed over the leaf and reports the repair: a
ledger import returns `torn_repair` and adds a `torn-member-repair` check and record to its
import receipt, and the chunk store indexes a `torn-member-repair` receipt naming the member
and both lengths. Sync and Iroh fetch treat a destination chunk shorter than its recorded
length as missing, so the copy repairs a true prefix and denies other short bytes. Any other
existing bytes keep the previous denial, and reads never repair. These publications use
`StaleStages::Keep`: content directories are flat and unbounded, so they never read the
directory to sweep stages an interrupted publication left (store scans skip stage names, and
such stages stay until removed by hand). Import receipts and heartbeats are evidence no start
reads; see the next section for the node-state records a start does read.

## Records a later start reads

`DirectoryRoot::write` is an in-place create-truncate-write without synchronization: a power
cut inside the page-cache writeback window (30 s by default on ext4) can leave the file empty.
The daemon therefore publishes every record a later start or serve run reads to admit a restart,
classify the previous run or bound a supervised serve run with `storage::publish_preserves`
(`DirectoryRoot::publish`: synchronized stage renamed onto the leaf, then directory
synchronization): the init configuration, profile resolution, identity receipt and identity, the
startup receipt, `control/current-run.preserves`, `control/node.lock.preserves`, the health
receipt (written by `node status`, a clean restart and a classified restart), the run's
classification and shutdown observations, the shutdown receipt, the
`control/service/<ref>.service-run-receipt.preserves` receipts a supervised serve run counts and
the `control/iroh-ingress/<topic>/<ref>.envelope.preserves` envelopes every serve tick scans. The
control-service lock `control/service/service.lock.preserves` is created with
`storage::publish_new_preserves` (`DirectoryRoot::publish_new`: synchronized stage linked onto the
leaf without replacement), so a lock another run created after the absence check, or at the
link itself, is never overwritten and the run fails with "already exists". A cut leaves each of
these records absent, previous or new and whole. Stages carry the reserved `.stage.` prefix, so
existence checks and reads see only committed records, and the next publication of the leaf
sweeps a stage a cut left. At two fsyncs per publication and one per synchronized removal: init
8, a first start 6, a clean restart 10, a classified restart 11 or 12, a serve-run start 2 (3
with stale-lock recovery), a serve-run end 3, a denied serve run 2, a stop 5, a `node status` 2
and each ingress envelope 2; an idle serve tick adds none.
`DirectoryRoot::publish` and `publish_new` report a permission-denied open of the leaf's lock
file, stage or commit as the typed `NodeStateWriteOpenDenied { path, errno }` naming the record,
as `DirectoryRoot::write` reports its failed open. On a read-only state root the publication
fails at the lock file before anything is created, so `node status` still fails with
`NodeStatusHealthOpenDenied` (`errno` 13) and an unchanged tree, as the NixOS VM storage-fault
check requires. `DirectoryRoot::remove_regular_file` synchronizes the parent directory after the
unlink, so a cut cannot bring back a removed node lock, service lock, shutdown receipt or
terminal observation beside records published after the removal.

Everything else stays in place without synchronization: heartbeats, loop, dispatch, outbox,
ingress and supervisor receipts, import receipts, adapter start and shutdown receipts, the
source-binding validation, the status and stop control receipts and the unclean-run denial
receipt. No start or serve run reads them to admit itself. Namespace removals
(`Scope::remove_regular_file`, such as control inbox entries) are not synchronized.
`storage::read_preserves`, and `storage::decode_preserves` for the supervised-run count and the
ingress scan, report an empty record as `torn node-state record <path>: empty (0 bytes)` and one
that does not decode as `torn node-state record <path>: undecodable (<n> bytes): …`. A legacy
torn service-run receipt or envelope still fails the run, now naming the record.

## Async and nested-store authority

r[impl molten.node.cap_std_async_authority] Live listeners, senders, ingress delivery, service loops, supervisor work, and target-side job execution carry the `molten-node-host` open root across async boundaries. Inner functions do not accept a host root path. Artifact, ledger, chunk, and delivery-idempotency adapters receive capability-derived store roots; Redb files are opened through those roots.

Node job execution reads the admitted DAG and recomputes its closure through the registry capability. Inline stages remain pure, and chunk source/materialization effects use the chunk capability. Typed-storage job stages fail closed until supplied with a capability-aware typed-storage adapter; they are never redirected through an ambient descendant path.

## Structural gate and evidence limits

r[impl molten.node.cap_std_regression_gate] The `node-state-ambient-filesystem-call` rule blocks direct ambient descendant I/O in converted node paths. The `node-state-root-reacquisition` rule blocks ambient root reopening in inner node and target-job code. Both rules have positive and negative fixtures and are exercised by the `node-state-authority` Nix check.

r[verify molten.node.cap_std_validation] Positive and negative tests cover bounded locators, sorted namespace I/O, wrong-root entries, missing parents, symlink and non-regular denial, restricted secret permissions, nested stores, and host-path replacement after root opening.

These checks establish scoped filesystem-authority threading and structural containment. They do not prove crash atomicity, distributed consistency, semantic job correctness, credential trust, peer authorization, durability, or release readiness.

## Startup source evidence and operator refresh

Fresh normal startup intentionally fails closed without independently authenticated exact-candidate evidence. It no longer invents a passing Octet receipt, treats package version as executable identity, or consumes prior clean-shutdown evidence before source admission. Both path and capability-rooted startup wrappers use the same loader. Source rejection leaves the active lock, startup/adapter receipts and prior shutdown evidence untouched.

The product producer profile is `nix/startup-source-binding.nix` (`molten-nix-source-binding-v2`), authored with `config/startup-source-profile.ncl`. Its reviewed same-source builders must compile the candidate and run the real primary/library Octet cohort from one immutable source. The producer reruns strict receipt evaluation and measures the actual ELF, source and compiler NAR bytes, complete candidate derivation input closure, policy/profile and retained cohort bytes. One hermetic derivation writes two outputs: the runtime binding `out`, with a detached `binding.json`, and the build attestation `attestation`. The executable does not embed its own hash. Direct invocation of the measurement script creates identity data only, never authoritative evidence.

The attestation's `build-closure` retains exactly six canonical graph categories: candidate build/compiler/runtime and gate build/compiler/runtime. The gate compiler is the actual distinct pinned Octet compiler, not an assumed alias of the candidate compiler. Each Nix-exported graph is retained and bound; the producer records a sorted deduplicated union of every referenced store root with its measured BLAKE3 NAR identity. The runtime binding retains only the `candidate-runtime` graph and its measured union as `runtime-closure`, and names the attestation by `provenance_ref`, the BLAKE3 of the attestation's `build-closure` bytes; it never names the attestation's store path or any derivation. Startup reconstructs the runtime union, rejects a missing graph or path, requires the output's signed Nix closure to be exactly that listing plus the output, and rehashes every listed NAR through the approved verifier (`nix hash path --type blake3 --format base16`, explicit `blake3-hashes` feature). The approval host runs `molten source-binding verify-attestation` for the full build closure (see [provenance](nixos-service-module.md#provenance-runtime-binding-and-build-attestation)). Merely recording graph references or compiler labels is insufficient. The signed runtime output also contains every production-built candidate `bin/` member as a regular executable ELF, including the native-extension and collaboration binaries; symlinks, wrappers and unsigned test-build substitutions are rejected.

Credential/bundle authoring can call `node_daemon::verify_selected_node_output_with_root` before executing a selected binary. This uses the same independently trusted signatures, declared runtime-closure measurement and artifact checks, but hashes the immutable selected `bin/molten` rather than the authoring process. It emits only `node-selected-source-binding-validation-v1` evidence and an `expected_startup_validation_ref`; it cannot construct a current-process startup token. The expected reference is a future executable binding, not evidence that startup occurred. Normal daemon/source admission remains hardwired to `/proc/self/exe` with no selected-output fallback, and must independently obtain the matching actual startup token.

The signer must be independently authorized for this reviewed producer profile. Have that authority sign the complete realized **input-addressed** output, using the existing Nix signing workflow, then provision `source-gate-trust.json` in the initialized node root through the operator's normal protected configuration channel. Do not copy a key from the evidence or automatically authorize a locally generated signing key. The trust record has schema `molten-node-source-trust-v1`, absolute approved immutable verifier path `nix`, exact `/nix/store/...` producer `output`, one full `public_key` (`name:base64`), and `selection` containing the exact BLAKE3 byte `binding_ref`, `policy_ref`, and `profile_ref`. These identities are measured from the realized binding and selected independently of untrusted evidence. The trust record itself is operator authority, not an artifact supplied by an evidence sender.

The loader clears inherited verifier environment, substituters, extra public keys, local secret-key trust and plugins. It rejects content-addressed trust bypass, requires the selected key's actual signature and invokes full NAR content verification with an explicit signature threshold. It then remeasures `/proc/self/exe`, gate cohorts and receipts and performs bounded pure candidate admission. This trusts the approved Nix verifier, store/kernel integrity during observation and the selected signer's adherence to the reviewed producer profile; it does not establish compiler correctness. A content hash, an unsigned local build or a key name alone cannot satisfy that boundary.

Startup validates the produced gate receipt from the signed output and reads no workspace files. Only two source-gate consumers run inside a node: the node control gate and scan-mode startup. Remote job admission, upgrade planning (including rewrite upgrade plans) and release promotion are separate CLI processes. The node control gate, scan-mode startup, remote job admission and upgrade planning all check strict gate receipts against the Octet configuration the executing binary was compiled from: the root `Cargo.toml` and `dylint.toml`, both embedded at build time. The configuration hash covers every byte of the root `Cargo.toml`, not just its `[workspace.metadata.octet]` table, so any edit to it, a dependency bump included, changes the expected hash. These consumers read no workspace files, so a packaged node runs from its state root or `/` with no checkout, and a receipt for any other Octet configuration still denies. Before they were bound to the built configuration, they read `./Cargo.toml` and denied every receipt outside a checkout. The repository's VM fixtures still run their node commands from the source tree, but source-gate validation no longer depends on it.

Release promotion binds the candidate it promotes instead. `molten dogfood release-promote` runs from the candidate source root and checks the receipt's configuration and profile hashes against that root's `Cargo.toml` and `dylint.toml`, the same tree its source-closure and Cairn checks read. A promoting `molten` built from other root manifests therefore still admits a correct receipt for the candidate, and a receipt for any configuration other than the candidate's denies. The workspace-evaluation commands also read the working directory, because they evaluate a local Octet run there: `molten test octet gate`, the warning baselines and remediation plans.

After one successful runtime-closure measurement, the loader may retain a cohort-local `cache/source-closure-validation.json` entry (`molten-source-closure-cache-v2`). Its key binds the exact output path, selected public key, measured closure schema, binding bytes, executing-binary measurement, and the retained `runtime-closure` plus its graph. Signature authentication, the output-closure check, executable measurement, retained-input identity checks, gate validation and bounded candidate admission still run on every invocation; only the repeated NAR rehash of the immutable runtime closure is skipped on an exact cache hit. A missing, malformed, or mismatched cache entry re-runs the complete measurement. The cache therefore relies on the same Nix store/kernel immutability and operator-controlled state-root assumptions as the loader itself; it does not expand authority or turn a previously measured closure into evidence for a different output or build.

When executable, source, dependencies, compiler, policy, profile or gate artifacts change, rerun the real producer, obtain its independently authorized signature, and replace the selected binding/cohort identities through the same protected operator channel. Merely editing references or signing an arbitrary caller-composed manifest is not refresh. For a controlled positive test, a separately provisioned explicitly experimental signing authority may be used; record it as experimental, never as production operator approval.

The producer binding and source-binding validation receipt are versioned. Version 2 (`molten-node-source-binding-v2`, `molten-nix-source-binding-v2`) replaced the version-1 full binding and the `molten-nix-guest-runtime-binding-v1` guest profile; both are refused. Incompatible producer or cohort changes require a new version. Existing startup receipt fields remain readable; accepted fresh receipts retain the exact binding in version refs and a `node-source-binding-validation-v2` reference, which records the binding schema, the producer profile, the binding, executing and gate refs, and `provenance_ref`. Legacy synthetic receipts remain historical diagnostics and never acquire real execution or authentication during replay. Explicit cfg(test) fixtures emit `node-source-fixture-validation-v1` and are unavailable to normal startup. Neither source-gate acceptance nor a positive experiment flips production admission or grants activation authority.
