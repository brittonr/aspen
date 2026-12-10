## Context

Aspen's `#![no_std]` kernel extraction (17 `molten-*-core` crates + `molten-core`) proved the value of strict crate boundaries. However, the root `molten` crate (`src/`) still holds 430,310 LOC stitched via tracked `parts/**/body.rs` `include!()` shards (725 in `src/` + 42 in `tests/` at `b39beb417`; 770 combined at `origin/molten` `7fecc578d`), 948 `#[path]` remaps, and 67 `compat_module!` aliases. Running this change FIRST as the sole Phase 1 foundation eliminates file-move races with every downstream transport, Raft, dataspace, Wasm SDK, CLI, and observability change.

## Decisions

### Decision 1: Coordinated Active-Change Handoffs, Unwinding `parts/**/body.rs` & Vertical Crate Path Map

**Choice:** Before moving any subtree still referenced by open `origin/molten` changes (`recover-single-member-disk-loss`, `check-raft-models-with-warpspec`, `add-live-disk-loss-campaign`), publish a per-subtree handoff ledger recording: active change owner, exact base revision, open verification rail (`tasks.md`), old→new path mapping, and the owner responsible for rerunning that rail after the move (never treating ancestry/rebase as completing open upstream work). Convert every tracked `parts/**/body.rs` `include!()` chain in `src/` and `tests/` (725 + 42 at `b39beb417`; 726 + 44 = 770 at `origin/molten` `7fecc578d`) into standard Rust submodules (`mod`), remove non-structural `#[path = "..."]` poetic remaps and `compat_module!` aliases, and split `src/` into six vertical shell crates (`crates/molten-transport-shell`, `crates/molten-raft-shell`, `crates/molten-dataspace-shell`, `crates/molten-runtime-shell`, `crates/molten-cli`, `crates/molten-harness`) while keeping the root `molten` crate as a thin facade and entrypoint:

| Legacy Root Path(s) | Post-C2 Owning Crate & Module Path |
| --- | --- |
| `src/fabric_transport/`, `src/content_store_adapter/`, `src/chunk/`, `src/content_replication/`, `src/federation/` | `crates/molten-transport-shell/src/{transport,content_store,chunk,replication,federation}/` |
| `src/fabric_consistency/`, `src/reliability/`, `src/raft/`, `src/coordination/`, `src/collaborationscope/` | `crates/molten-raft-shell/src/{raft,fastpath,reliability,control_registry,coordination,collaboration_scope}/` |
| `src/runtime/dataspace/`, `src/remote/` | `crates/molten-dataspace-shell/src/{local,federated}/` |
| `src/node/`, `src/addressable_actor/`, `src/system_extension/`, `src/wasm/`, `src/fabric_membership/`, `src/fabric_observability/`, `src/fabric_time/`, `src/fabric_durability/`, `src/world*/`, `src/job/` | `crates/molten-runtime-shell/src/{node,actor,extension,wasm,membership,observability,time,durability,world,job}/` |
| `src/main/`, `src/cli/` (user/operator commands) | `crates/molten-cli/src/` |
| `src/cluster_harness/`, `src/fabric_simulation/`, `src/prod/soak.rs`, `src/capability_qualification/`, CLI `*Fixture*` runners | `crates/molten-harness/src/` |

Check tracked manifests, package identities, and build closure against an explicit inventory; never delete untracked developer-local directories or `.pi/` state.

**Rationale:** Establishes one stable, unambiguous module topology before C1/C3/C4/C5/C6/C7 touch shell code, unlocks parallel Cargo compilation, and keeps CI checks purely reproducible over tracked Git state.

**Rejected Alternatives:**
- *Run C1 and C2 in parallel*: Causes destructive merge conflicts on identical Iroh, Raft, and content shards.
- *Enforce deletion of untracked working-tree directories in CI*: Non-reproducible in Git-sourced Nix derivations and risks destroying preserved `.pi/` state (`AGENTS.md`).

### Decision 2: Retire Wasmtime 33 `component-rpc` Pilot Cleanly First (No Reverse C4 Dependency)

**Choice:** Remove `component-rpc`, `component-rpc-telemetry`, `src/componentrpc/`, and the pinned `wasmtime = "=33.0.0"` / `wasmtime-wasi = "=33.0.0"` / `wrpc-*` dependency graph unconditionally in C2. Explicitly update the accepted `component-rpc-pilot` specification via `## MODIFIED Requirements` so `cairn sync` produces a consistent spec that (a) marks the Wasmtime 33 wRPC hello-world profile retired and denied fail-closed, (b) preserves historical pilot evidence intact, and (c) states the exact invariants (Mantle materialization, dual wire/Preserves identity retention, admitted fabric transport, full Basalt/UCAN authority, replayable transcripts, diagnostic-only telemetry, pure functional core, non-claims) that any future versioned Wasmtime 49 RPC profile (such as C4's `molten-fabric-wit-rpc-v1`) must satisfy.

**Rationale:** Breaks the prose cycle with C4, eliminates duplicate Cranelift codegen builds and unpatched Wasmtime 33 advisories immediately, and prevents post-sync specification contradictions.

**Rejected Alternatives:**
- *Keep `component-rpc` requirements untouched while deleting its code*: Leaves synced accepted specs demanding deleted Wasmtime 33 wRPC functionality.

### Decision 3: Truthful Default-Linux Dependency Audit Remediation & Safe Redb 4.x Unification

**Choice:** Follow `docs/dependency-audit-upstream-ownership.md` and `docs/dependency-audit-remaining-findings.md` faithfully by separating the four distinct remediation tracks rather than misassigning external registry/metadata defects to Aspen's inventory:
1. **Immediate workspace removals, `iroh` `1.5.0` upgrade & Redb unification**: Remove unused `iroh-docs 0.101.0` from `Cargo.toml` (eliminating its duplicate `redb 3.1.3` edge alongside `redb 4.1.0`); execute a synchronized minor upgrade of `iroh` `1.1.0` → `1.5.0` + `iroh-relay 1.5.x` (advancing the resolved `iroh-metrics` lock to the `>=1.0.2` cohort consumed by C6, coordinated with `OnixResearch/kiln`, verifying the upgraded lock **remains unaffected** by `RUSTSEC-2026-0346..0349` on `rustls >= 0.23.46` and `GHSA-9v2v-w4v3-3qqq` by avoiding the affected `1.4.2` relay window, dropping `hickory-resolver` for `n0-dns-resolver`, and enabling `iroh::dns::FallbackMode::Never` and `SendStream::set_affinity` for C1); upgrade `verified-logic` (`OnixResearch/basalt`) from `redb` 2.x to 4.x and `durable-authority-state-redb` (`https://seed.radicle.garden/z3kGDT73ja8rewvGLwJFLF5MTx1ih.git`) from `redb` 3.x to 4.x, verifying compatible on-disk Redb migration/readback controls on retained store fixtures before dropping `redb` 2.x/3.x from `Cargo.lock`.
2. **Upstream package & resolver unblocks**: Consume Basalt's already-landed `264d248` (RS256/`ring`) and `1c142e2` (`k256 0.14.0`) once Iroh's crypto stack unblocks `hybrid-array 0.4.13+`/`ctutils`; track upstream registry releases for `secretspec` (`rsa 0.10`) and `nickel-lang-vector` (`imbl 0.2`) without introducing unverified `[patch]` workarounds.
3. **Upstream shipped license/SPDX metadata & reviewed source policy**: Missing shipped crate license files and missing SPDX metadata cannot be fabricated by editing Aspen's inventory; remediate upstream package metadata or reviewed scanner-visible source/license policy rules so the real scanner reads corrected inputs.
4. **Synchronized release-dependency profile & release-evidence repin**: Move the release-dependency profile, flake inputs, manifests, locks, hashes, all 20 `unit2nix` plans, notices, and the four release-evidence sources together in lockstep, verifying via `checks.dependency-audit-scanner-fixture`, `nix run .#dependency-audit`, and `nix run .#dependency-audit-controls`.

**Rationale:** Eliminates partial "3-CVE" or inventory-only misconceptions, respects release-evidence pin coupling, and protects existing on-disk Redb stores during major-version unification.

### Decision 4: Modular `nix/checks/*.nix` and Reproducible Lattice 20-Plan Workflow

**Choice:** Extract the 4,157-line inline `checks` block in `flake.nix` into focused modules under `nix/checks/` (`core.nix`, `no-std-kernels.nix`, `octet-cairn.nix`, `vm-tests.nix`, `policy-and-docs.nix`, `feature-matrix.nix`). Replace multi-stage Bash orchestration in `scripts/git-source-hashes.sh` / `scripts/no-std-kernel-plans.sh` with a typed Lattice workflow `workflows/sync-build-plans.ncl` executed with a pinned `lattice` executable and explicit isolated `data_dir`, bound roots, and `effect_authority` via the verified Lattice CLI contract (`../lattice/README.md:115-149`):
1. `lattice --config <config> import workflows/sync-build-plans.ncl` (validates workflow and records verified revision in the isolated `data_dir`);
2. `lattice --config <config> authority inspect sync-build-plans` (inspects workflow, machine, policy identities, and required grant tuples before granting effects);
3. `lattice --config <config> run sync-build-plans --output json` (tested from an empty isolated store, distinguishing effect-free cassette replay from fresh execution).
Put iteration across all **20** build plans (`build-plan.json`, `release-policy-build-plan.json`, `molten-core-no-std-build-plan.json`, and all 17 `nix/no-std-kernels/*.build-plan.json`), freshness barriers, and failure retention directly in the Lattice DAG; route any plan-generator bug upstream to `brittonr/unit2nix` (`flake.nix:16-17`).

**Rationale:** Makes `flake.nix` maintainable, eliminates omitted plans (`molten-core-no-std-build-plan.json`), and enforces the Lattice-First Orchestration Mandate with a reproducible invocation contract.

### Decision 5: Canonical `wasm_component::r#ref`, Local `inherited_debt_guard.rs` Fix & Pilot Dispositions

**Choice:** Replace `Debug`-formatted profile hashing in `wasm_component::r#ref` with canonical packed Preserves (`molten-preserves-core`) + domain-separated BLAKE3, versioning the ref domain cleanly and adding a regression test proving invariance to `Debug` text. Fix macro-wrapped verify-marker traversal directly in Aspen's implementing guard `tools/tracey/inherited_debt_guard.rs` (`flake.nix:3384-3399`) with both compiled-macro positive controls and uncompiled-module negative controls, then restore the 9 stripped D1 verify markers. Keep any `OnixResearch/cairn` validator pin update strictly a reviewed pin/re-vendor/re-export/drift-check change—never an ambient `main` parity requirement. Record explicit reviewed dispositions (graduate or archive cleanly) for `pilots/orchestration` and `spacewasm-pilot`.

**Rationale:** Routes the actual guard bug to its real owner (`tools/tracey/inherited_debt_guard.rs`) and preserves pinned-validator determinism (`cairn-policy/UPSTREAM.md`).

## Cross-Repo Rising-Tide Boundaries

- **`OnixResearch/basalt`** (`https://github.com/OnixResearch/basalt.git`): Upgrade `verified-logic` from `redb` 2.x to 4.x with regression tests merged to `main`. Note that Basalt's `264d248` (RS256/`ring`) and `1c142e2` (`k256 0.14.0`) already landed upstream (`docs/dependency-audit-upstream-ownership.md:19-40,72-89`); adopting them in Aspen waits on the external `secretspec` (`rsa 0.10`) release, Iroh crypto-stack `hybrid-array 0.4.13+`/`ctutils` compatibility, and the synchronized release-dependency profile repin.
- **`OnixResearch/kiln`**: Coordinate the `iroh` `1.1.0` → `1.5.0` minor upgrade cohort alignment so Aspen and Kiln maintain verified wire/dependency compatibility.
- **`durable-authority-state`** (`https://seed.radicle.garden/z3kGDT73ja8rewvGLwJFLF5MTx1ih.git`): Upgrade `durable-authority-state-redb` from `redb` 3.x to 4.x with crash/readback tests; bump Aspen's pin.
- **`nickel-eval`** (`https://seed.radicle.garden/z21miuQLqLwe1HkaMu2mEZy5fdG9F.git`) & Nickel cohort: Track upstream `nickel-lang-vector` `imbl 0.2` remediation for `imbl-sized-chunks@0.1.3`; bump Aspen's pin once available.
- **`brittonr/unit2nix`** (`flake.nix:16-17`): Fix any plan-generation defect across the 20 workspace/core/no_std plans upstream rather than post-patching JSON plans in Aspen.
- **`OnixResearch/vein` & `OnixResearch/lattice`**: Fix any missing workspace seam check or Lattice workflow primitive upstream with regression tests on `main`.

## Risks and Mitigations

- **Rebasing across `origin/molten` R7 commits**: *Mitigation*: Start strictly from integrated `origin/molten`, preserving `add-raft-pre-vote`, `recover-single-member-disk-loss`, `isolate-harness-port-claims`, and `verify-production-evidence-content`, and land unwinding in atomic per-subsystem slices.
- **Redb 2.x/3.x → 4.x on-disk incompatibility**: *Mitigation*: Run explicit readback/migration controls on retained Redb fixtures before removing older `redb` versions from `Cargo.lock`.
- **Unregistered vertical crates skipped by CI**: *Mitigation*: Follow the exact workspace crate registration checklist (`Cargo.toml`, Octet `default_scope`, `[profile.release.package]`, `moltenOwnedCrates`, `license-policy.tsv`) and verify `checks.nextest`, `checks.octet-workspace`, and `checks.ci-coverage-audit`.

## Testing and Verification Strategy

- **Positive & Negative Structural Controls**:
  - Planted `parts/**/body.rs` `include!()` shard → structural check denies with file/line;
  - Planted `compat_module!` alias or unapproved `std::fs::` call → Vein/structural guard denies;
  - Requesting retired `--features component-rpc` or Wasmtime 33 profile → Cargo/admission fails explicitly;
  - Planted stale plan in any of the 20 `unit2nix` plans → `workflows/sync-build-plans.ncl` failed-stage gate halts without promoting;
  - Planted duplicate `wasmtime` or `redb` major version → lockfile hygiene gate denies;
  - Compiled-macro positive + uncompiled-module negative controls in `tools/tracey/inherited_debt_guard.rs`;
  - `wasm_component::r#ref` `Debug`-mutation invariance test.
- **Real Audit & Full CI Rails**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo nextest run`, all `<kernel>-no-std` checks, `checks.octet-workspace`, `checks.feature-matrix`, `checks.license-boundary`, `checks.dependency-audit-scanner-fixture`, `nix run .#dependency-audit`, `nix run .#dependency-audit-controls`, `checks.inherited-tracey-debt`, `nix run .#cairn-validate-strict`, and `nix flake check`.
- **Build Timings**: Record cold clean build timings separately from warm incremental crate `cargo check` (<15s target) and warm cached `nix flake check` (<15m target).

## Claim and Non-Claim Boundaries

- **Claims**: Zero tracked `parts/**/body.rs` shards and `compat_module!` aliases, published 6-crate vertical shell topology with Vein seams, clean Wasmtime 33 pilot retirement, single Wasmtime 49 + Redb 4.x closure, passing default-Linux dependency audit across all finding classes, modular `nix/checks/*.nix` + 20-plan Lattice sync, canonical `wasm_component::r#ref`, and repaired `tools/tracey/inherited_debt_guard.rs`.
- **Non-Claims**: Structural refactoring, audit passage, and warm build speedups do not establish live multi-host networking, Wasm effect execution, or cluster production readiness.
