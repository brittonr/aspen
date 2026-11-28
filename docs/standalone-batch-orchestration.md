# Aspen standalone batch orchestration pilot

<!-- r[impl molten.batch_orchestration.vendor] -->
<!-- r[impl molten.batch_orchestration.boundary] -->

`pilots/orchestration` is an Aspen-owned, nine-crate workspace for a
single-controller, multi-worker DAG service. It is independent of the root Cargo
workspace and does not register a system extension in the main runtime. Its
import-free component deployment remains separately selected from the opt-in
`pure-net-eval/v1` native pure workload.

The immediate consumer is an operator running bounded, import-free component DAGs
with a separate controller/worker database and explicit peer enrollment. The
durable contribution is a repeatable pilot with pure allocation and DAG cores,
application-owned ports, real Redb/Iroh/Wasmtime adapters, a lockfile, an operator
CLI and a multi-process exercise. Aspen contributors own maintenance under
`pilots/orchestration`.

## Provenance and repairs

[The provenance record](../pilots/orchestration/source.ncl) identifies the reviewed
repository-root candidate archive by BLAKE3, its member prefix, the original Molten
base `bb6f3830ee7327da9875ea85a8c8e25697eddc35`, the 2026-09-09 independent review,
and every adoption repair. Imported Rust source carries AGPL-3.0-or-later headers;
dependencies retain their upstream terms.

<!-- r[verify molten.batch_orchestration.repairs] -->

- `adapters/src/storage.rs` imports `redb::ReadableDatabase` for read transactions
  and propagates failures configuring immediate durability before table mutation.
  Storage tests cover canonical state/content reopen, CAS conflict and exclusive
  process ownership.
- `adapters/src/root.rs` opens the held directory with real read flags before
  synchronization instead of passing a cap-std `O_PATH` descriptor to `fsync`.
  `adapters/tests/root.rs` exercises create/synchronize/replace after the directory
  is renamed, rejects a create-only overwrite and checks the replacement stayed
  beneath the held capability. Existing storage tests reject traversal and a
  symlinked database.
- `Resources::checked_add` retains checked CPU, memory and slot arithmetic; all
  callers use the fallible name.
- `Command::Schedule` borrows its transient request. This removes an oversized
  command variant and a redundant request clone without introducing a heap box.

## Repeat the exercised path

<!-- r[verify molten.batch_orchestration.validation] -->

From the repository root, use its pinned Nix development shell:

```sh
CLIPPY_STRICT=1 nix develop -c bash pilots/orchestration/scripts/verify.sh
nix develop -c bash pilots/orchestration/scripts/demo.sh
```

The first command checks the dependency boundary, formats source, runs all
standalone workspace targets, runs warnings-denied Clippy and builds the release
CLI. It retains `pilots/orchestration/target/validation/verify.log`. The committed
standalone `Cargo.lock` resolves public registry dependencies separately from
Molten's root lockfile. The toolchain is `nightly-2026-05-26`.

The demo launches real controller and worker processes, submits a two-task DAG,
fetches the final object and requires exactly `b"ok"`. It retains its private run
directory and stops only its own children. `CARGO_TARGET_DIR` is supported for the
release executable; set `TMPDIR` to a filesystem with space for state and logs.
Do not publish `identity.key`, private deployment roots or database contents as
public evidence. The separate CLI integration test uses two workers and exercises
restart persistence, duplicate submission, unenrolled-peer denial and cancellation.

## Historical scheduler patch

<!-- r[verify molten.batch_orchestration.reference] -->

The source archive retains its original guarded `apply.py`. Its default invocation
is the dry-run check (there is no `--check` argument). It validates the exact HEAD,
original Git blob identities, a clean worktree and absence of overlay destinations
before generating a patch. Apply and test it only in a fresh worktree at
`bb6f3830ee7327da9875ea85a8c8e25697eddc35`, never over a moved mainline checkout.

Current mainline uses an assignment token binding job, owner and lease epoch in
`crates/molten-core/src/fabric_simulation/builtin/lease.rs`. The historical overlay's
`lease_epoch` command field is not reapplied or substituted for that contract.
The adoption's historical test execution and moved-checkout refusal are recorded
with its Cairn evidence; passing the standalone workspace alone does not validate
that scheduler patch.

## Native integration remains separate

<!-- r[impl molten.batch_orchestration.integration] -->

[The port integration plan](../pilots/orchestration/docs/MOLTEN-INTEGRATION.md)
names each owner, the pilot port, the integration law and the required follow-on
gate for lifecycle, placement, reservation persistence, coordination delivery,
content identity, admission, execution/supervision and observability. There is no
port rewiring in this adoption. Root workspace membership, dispatcher, ALPN
registries, system-tier manifests and Basalt/Cairn admission remain unchanged.

Operator policy is not production admission. Same-host evidence does not qualify
cross-host networking, controller HA, production isolation, valuable workloads or
exactly-once external effects. No fixture proves Wasmtime, component, worker,
transport or whole-system correctness, or release eligibility.

## Durable progress and original scene renderer

The versioned [batch progress contract](../pilots/orchestration/docs/PROGRESS.md)
projects only controller-accepted durable artifacts and terminal runs. State,
progress events and cursor position share one immediate-durability Redb
transaction; snapshots and watermarks share one read transaction. Accepted event
identities are canonical Preserves/BLAKE3 and bind the exact run/job/task/attempt.
There is no parallel job ledger or transport, no implied cancellation on
disconnect, and no promise of permanent content retention.

The [original CPU renderer](../pilots/orchestration/render/README.md) supplies a
640x360 RGB8 scene, a complete versioned manifest, stable tiled work and checked
assembly through the existing import-free component ABI. It fits within 64 tasks
and 4MiB objects without widening execution authority. Existing `molten-*` crate,
binary and wire names retain Aspen's internal Molten codename.

The standalone package explicitly includes the shared
`crates/molten-core/src/committed_stream` source, rather than copying its core or
depending on unrelated private dependencies. A pilot-directory-only source archive
is not sufficient. After the parent regenerates/reviews the standalone and guest
Cargo locks through Cargo, the authored entrypoints are:

```sh
nix-build pilots/orchestration/default.nix
nix-shell --pure pilots/orchestration/render/shell.nix \
  --run 'bash pilots/orchestration/scripts/render-demo.sh'
nix-shell --pure pilots/orchestration/render/shell.nix \
  --run 'bash pilots/orchestration/scripts/progress-conformance.sh'
nix-shell --pure pilots/orchestration/render/shell.nix \
  --run 'bash pilots/orchestration/scripts/render-faults.sh'
```

The process campaign defines dispatch, output persistence, atomic terminal/progress
commit, lost notification replies, active worker loss/reconciliation, explicit
cancellation, fuel/deadline/output exhaustion, peer denial, replay and retention
overflow. The [progress record](../pilots/orchestration/docs/PROGRESS.md) retains
the corrected same-host run's four storage and six generic process cases; the
[renderer record](../pilots/orchestration/render/README.md) separately retains the
33-output demo, duplicate/restart/replay and fresh-repeat checks. Neither record
alone establishes that every component-dependent renderer fault ran on that
cohort. Retain exact source, environment, public projections, accepted bytes and
command outcomes for each selected campaign. Temporary tmpfs operation proves
neither NVMe nor machine-loss durability. Actual two-host direct-LAN execution
remains required for cross-host qualification; no such evidence is supplied here.

## Opt-in sequential pure-net service

<!-- r[impl molten.pure_net.profile] -->
<!-- r[impl molten.pure_net.evidence] -->

The immediate consumer is an operator submitting bounded pure I64 source through
the existing standalone DAG service. `pure-net` adds a reusable exact-source
producer bridge, retained-arena sequential reduction and independent source
reference; it does not add a scheduler, attempt database or node-daemon service.
Molten contributors maintain the snapshot importer, bridge, adapter and
[operator procedure](../pilots/orchestration/README.md#explicit-pure-net-workload).

The installed manifest binds the exact executable/compiled closure, pinned Noble
source and Aspen overlay, rules/arithmetic/readback, finite limits and canonical
schema. Separate manifest/program grants and fresh publication admission are
required. The existing accepted/begin/finish, stopped retry, cancellation and
output-copy transactions remain authoritative. An async waiter retains neither
permission to restart nor proof that blocking work stopped; the computation
holds the exclusive database lifetime through completion.

Evidence classes remain distinct:

| Class | Supported observation | Not established |
|---|---|---|
| Authored source/fixtures | Declared contracts, cases and executable commands | A passing execution |
| Deterministic local execution | Complete independently expected arithmetic, malformed/boundary refusal, cumulative work and canonical receipt replay | Host isolation or arbitrary Noble semantics |
| Actual same-host process restart | Killed/reaped worker, exclusive reopen, durable attempt reconciliation and at most one accepted completion | Machine-loss/NVMe durability or cross-host behavior |
| Diagnostic baseline | Frozen net/source-reference cases, phase/end-to-end/retry costs, logical arena events and separately scoped worker memory/allocations | Speedup, default adoption or canonical timing identity |
| Cross-host/parallel/checkpoint | No qualification supplied by this sequential delivery | Any such profile's readiness |

The producer's frozen performance NO-GO is preserved. Trusted in-process native
calculation is not a sandbox. Worker OS limits and logical reservations have
different scopes; a stopped exhausted job must release its permit so unrelated
work can progress. The linked operator commands reproduce the bounded local
qualification. Public evidence must exclude raw keys, roots, private addresses
and profiler traces; canonical semantic receipts exclude diagnostic timing and
allocator/process identity.

The standalone Octet metadata selects the new `molten-pure-net` bridge for direct
source-shape checking. It is not an Octet qualification of the pre-existing
standalone adapters or upstream Noble crates. Workspace Cargo tests/Clippy and
the exact-source snapshot check remain separate rails; `warning-only` is a
source-policy denial even when the producer exits zero.

The [bounded qualification observation](../.cairn/archive/2026-11-17-add-pure-net-eval-service/evidence/qualification-2026-11-17.json)
records 153 passing workspace tests, three unselected renderer-specific cases,
the clean producer-bridge source check, the realized Nix package, nine actual
worker-loss boundaries and eight retained canonical success/denial objects.
The [matched measurements](../.cairn/archive/2026-11-17-add-pure-net-eval-service/evidence/matched-baseline-2026-11-17.json)
retain twelve uninstrumented and twelve separately instrumented cases, including
unfavorable results. The [requirement/case map](../.cairn/archive/2026-11-17-add-pure-net-eval-service/evidence/requirement-map.ncl)
distinguishes expected-denial assertions inside passing tests from an actual
nonzero command exit. Neither the measurements nor archival grants authority.
