# Repository Guidelines

AI-assistant guidance for **Aspen** in `brittonr/aspen`. Contributors maintain this guide alongside the manifests, governing docs, and accepted requirements.

Aspen is the project and release name. Molten is an implementation codename retained in the `molten` branch, executable, crates, and protocol identifiers. Use **Aspen** in project descriptions and public-facing prose. Preserve literal identifiers, commands, paths, and historical records unless a separate compatibility change explicitly renames them.

## Project Overview

Aspen is a runtime for building distributed systems with explicit authority, bounded effects, and deterministic replay. Canonical Preserves envelopes carry data and evidence across subsystem boundaries. Pure primitives own deterministic laws/plans; capability-rooted adapters perform effects; manifest-installed system extensions own distributed-service semantics.

Non-negotiable boundaries:

- **Deterministic playback:** identical artifacts, dependency closure, initial state, policy/schema refs, handler profile, and seed or recorded effect log reproduce identical canonical traces, receipts, outputs, and final-state hashes.
- **Identity:** BLAKE3 over canonical packed Preserves bytes, never Rust layout, debug output, or rendered logs.
- **Authority:** identity, verification, connectivity, and successful output do not grant permission. Logs/JUnit cannot override canonical deny receipts.
- **Consistency:** the in-tree replicated Raft (`fabric_consistency::raft`) backs the reliability and collaboration-scope services; coordination locks/leases/registries and job scheduling run on the single-process control registry (`raft_control_plane`), which serves `local-committed`/`local-stale` reads and denies `linearizable`. Neither calls Trellis (Trellis backs choreography and `job_dag` helpers). Consensus is for control-plane state, not ordinary actor traffic. OpenRaft is not used.

## Architecture & Data Flow

| Owner | Responsibility |
| --- | --- |
| Root `molten` crate (`src/`) | Facade, canonical runtime kernels, encoding, ports, adapters, orchestration, CLI. Not all root code is pure. |
| `crates/molten-core/` | In-memory decision cores, transitions, typed identities, plans. No filesystem/process/network/clocks or execution/backend runtimes. Without the default `std` feature it is `#![no_std]` + `alloc`, with a crate-wide prelude that provides `Vec`/`String`/`Box`/`ToString`/`ToOwned`/`format!`/`vec!`. Non-test code names everything else through `alloc::`/`core::`, never `std::`. Only `live_binding` and `world_merge` (`kamacite-core`) and `world_branch_authority` (`basalt`) are `std`-gated. `checks.molten-core-no-std` enforces this (see [docs/modularity-boundaries.md](docs/modularity-boundaries.md#molten-core-no-std-scope)). |
| `crates/molten-node-host/` | Capability-rooted node state, typed local stores, shared `MoltenError`/`Result`; no CLI/workload/release semantics. |
| `crates/molten-release-policy/` | Normalizes policy/repository observations for the pure `molten_core::release_dependency` validator. |

Typical flow: Nickel exports → validated typed inputs → event/transition preview → policy/capability/budget admission → commit or rollback → admitted shell effects and canonical receipts.

Shells own effect order; adapters supply mechanisms, not policy. Preserve **authority check → transition → persist intent → effect → commit** where required. Post-effect failure is uncertainty, not policy denial; see `src/fabric_membership/{ports,shell}.rs`.

Iroh supplies peer transport/blobs/docs; Redb supplies durable metadata; Wasmtime and Steel supply admitted execution/predicates. Runtime snapshots carry explicit logical time, RNG state, and effect sequence.

## Key Directories

| Path | Purpose / caution |
| --- | --- |
| `src/runtime/`, `src/fabric_*/`, `src/world*/` | Runtime and domain composition; public module names often differ from directories. |
| `src/cli/`, `src/main/` | Parsing, dispatch, imperative orchestration. |
| `tests/` | Integration entrypoints, split suites in `parts/`, canonical `fixtures/`, traceability matrix. |
| `config/` | Nickel contracts/profiles/negative fixtures and generated exports; edit sources, not exported JSON. |
| `checks/`, `scripts/`, `tools/` | Focused Octet workspaces, maintenance codemods, hashing, Tracey/license guards, ast-grep audits. |
| `docs/` | Governing docs; `handbook/` gives workflows, `technical/` explains implementation. |
| `.cairn/`, `cairn-policy/` | Accepted specs, active changes, archives; reviewed Nickel lifecycle policy and generated JSON. |
| `wit/`, `evidence/`, `release/` | Component contracts, append-only evidence, frozen pilot release material. |

Do not extend non-workspace `crates/aspen-*` or use legacy `openspec/` as lifecycle authority. Preserve `.cairn/archive/`, older `cairn/archive/`, and historical evidence. Leave `.pi/`, `.agent/`, `.claude/`, `.dogfood-runs/`, and `mutants.out/` alone; do not hand-edit `target/`. Never recreate removed components to satisfy historical prompts.

## Development Commands

Run from this repository inside `nix develop` (or direnv's `use flake`). The shell supplies tools, **not a freshly built `molten` binary**.

```sh
nix develop
cargo check --workspace --all-targets
nix build
cargo run -- --help

cargo nextest run
cargo nextest run --profile fast-core
cargo test --lib distributed                      # focused Cargo fallback
cargo test --test cliharness ci_run_receipt

cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo octet check --artifact-dir target/octet
cargo octet check -p molten --artifact-dir target/octet-lib -- --lib

nix build .#checks.x86_64-linux.nextest             # hermetic test check, every workspace member
nix build .#checks.x86_64-linux.molten-core         # one member: also molten-node-host, molten-release-policy
nix build .#checks.x86_64-linux.nixos-vm-multinode  # two signed nodes: real VM execution, live A-to-B send, derived shard receipt
nix build .#checks.x86_64-linux.nixos-vm-unsigned-startup-denial  # unsigned build fails closed; no node logic
nix flake check                                  # full CI rail
```

Live Iroh control transport binds `127.0.0.1` with relays disabled by default. Cross-host runs opt in with an explicit `IP:PORT`: `molten node serve --live-iroh --live-bind` for the listener and `molten node live-workflow-bundle-apply --send --live-bind` for the sender. The ticket advertises exactly the bound address. Wildcard (`0.0.0.0`, `::`), multicast and port-0 addresses are refused, and peer admission is unchanged.

`nix run .#nextest-ci` wraps local `cargo nextest run --profile ci`; it is not the hermetic test check. `nextest-config` is the flake check for profile readback; it also denies a `ci`/`deterministic` filter that drops a workspace member.

**Exact CI workspace scope** (see [distributed testing](docs/distributed-testing.md#ci-workspace-scope)):

- Tests: the `ci` and `deterministic` profiles select every workspace member with `all()` (`molten` plus every `crates/molten-*` directory, which `Cargo.toml` declares as `members = [".", "crates/molten-*"]`); `scripts/ci-coverage.py nextest-scope` evaluates their filters per member and denies one that drops a member. `checks.nextest` runs every member's unit2nix test binaries (kernels under default features; `checks.<kernel>-no-std` gates no_std builds) and denies a member that executed no test. `checks.molten-core` also requires every `#[hegel::test]` in `crates/molten-core` to run and pass.
- New kernel crate registration in the root `Cargo.toml`: the `crates/molten-*` glob already makes a `crates/molten-<kernel>` directory a member; add its `molten-<kernel> = { path = ... }` dependency, one `"-p", "<crate>",` line in `[workspace.metadata.octet] default_scope`, and one `<crate> = { overflow-checks = true }` line in `[profile.release.package]` (plus `moltenOwnedCrates`, `noStdKernels`, `license-policy.tsv` and `scripts/no-std-kernel-plans.sh`). The nextest aggregates need no edit.
- Octet: `[workspace.metadata.octet] default_scope` (plain `cargo octet check`, the strict gate, the startup binding) lists every workspace member, and every member stays at zero findings. `checks.octet-workspace` runs the pinned cohort over every member and denies any finding, a member missing from `default_scope`, or a planted `molten-core` violation that does not surface (`scripts/ci-coverage.py octet-clean`).
- Cairn: `checks.cairn-validate-strict` and the pre-push hook use the pinned `cairn-validator` flake input and its packaged policy export.
- Features and ignored tests: `checks.feature-matrix` compiles every optional feature alone and, per test target (library, binaries, integration tests), runs the tests that exist only under the feature union, requiring each feature-gated target to execute tests (exceptions live in `config/testing/feature-gated-targets.toml`), plus the DoltLite oracle; `checks.ci-coverage-audit` holds every `#[ignore]` test to `config/testing/ignored-tests.toml`, and each Nix rail named there checks its own run evidence with `ci-coverage.py ignored-rail-evidence`.

When source-gate evidence is required, follow the complete [strict sequence](README.md#development): both Octet runs → object-corpus receipt → artifact import/gate/remediation plan → Cargo tests → Clippy → strict Cairn validation. Octet `warning-only` denies even if the producer exits zero.

```sh
nix run .#cairn-validate-strict   # pinned validator + its policy export; same as checks.cairn-validate-strict
```

Installed hooks enforce whitespace/formatting/Octet on commit and push; pre-push adds the same pinned strict Cairn validation, even for prose-only commits.

### Repository workflow

- Mainline: **`molten`**; remote: `git@github.com:brittonr/aspen.git`. Never merge/overwrite legacy `main`, force-push, or create pull requests.
- Cairn implementation uses dedicated worktrees from current `origin/molten`. Fetch before integration; merge advanced upstream into the change branch and rerun checks. Integrate by fast-forward; verify the completion commit is on `origin/molten` before removing the worktree.
- Gate order: proposal → design → tasks → implementation → validation → review → sync → archive → commit → push. Use `cairn change list --root .`; guidance/generated plans do not authorize completion or publication.
- Resolve requirement/design changes first. Preserve unrelated work and failed-attempt evidence; stop only task-owned processes and remove only task-owned scratch paths.

## Engineering & Code-Quality Invariants

- **Move bug classes to compile-time errors**: Whenever fixing a runtime bug caused by a silent fallback (`sentinel_fallback`), wildcard catch-all (`_ =>`), implicit placeholder default (`explicit_defaults`), ignored `Result` / `#[must_use]` return value (`ignored_result`), unbounded buffer/collection growth (`unbounded_collection_growth`), stringly-typed dispatch, or swapped primitive arguments (`ambiguous_params`, `numeric_units`), encode the invariant in the type system so the bug class cannot compile again (exhaustive `match` over typed enums without silent wildcards, `const` invariant assertions, `#[must_use]` on fallible APIs, domain newtypes, explicit constructors, and bounded capacities).
- **Never paper over safety lints with suppressions**: Do not add new `#[allow(...)]` suppressions for bug-class lints (`catch_all_on_enum`, `foreign_enum_catch_all`, `state_machine_exhaustiveness`, `sentinel_fallback`, `ignored_result`, `unbounded_collection_growth`, `explicit_defaults`, `no_unwrap`, `no_panic`, `unchecked_narrowing`, `raw_arithmetic_overflow`). When touching a file with legacy suppressions, burn them down by fixing the root cause; once a lint reaches zero across a workspace, add it to the repo's CI / Octet forbidden-suppression ban list with a negative self-test.
- **Extract toward hexagonal / FCIS & share pure cores**: Whenever fixing a bug or editing a file, look for pure domain logic, state transitions, wire/data facts, or policies that can be extracted into a framework-free Functional Core behind explicit hexagonal ports/adapters (checked with Vein structural seams and Octet `core_source_scopes`). Share pure cores across components (e.g., server & client) instead of duplicating wire constants or rules, and keep the base runtime a composable engine with domain features built as plugins over engine ports.
- **Ratchet structural & concurrency bounds downward**: Treat schedule/concurrency ceilings (exclusive systems, sync barriers), structural seam ceilings (Vein), and file-size god-module boundaries as one-way ratchets — never raise a ceiling to work around a feature; instead convert to typed/parallel boundaries or decompose into cohesive submodules and tighten the ceiling constant when lowered.
- **Determinism at the core, effects at the shell**: Keep wall-clock time (`ambient_clock`), randomness (`ambient_random`), environment variables (`ambient_env`), and I/O at the imperative shell behind explicit ports/resources so pure cores remain deterministic and unit-testable without mocks, sockets, or GPUs.

## Code Conventions & Common Patterns

- **Facade navigation:** follow `#[path]` mounts in `src/lib.rs` and `compat_module!` mappings in `src/parts/lib/p000/body.rs`. Example: `src/node/runtime.rs` → internal `kernel` → public `node_runtime`. `core_api` re-exports `molten_core`; do not invent a second facade convention.
- **Textual parts:** `parts/**/body.rs` contains real implementation sharing the enclosing scope/imports. Follow the actual `include!` list, not numeric order: `src/node/runtime.rs` loads `p006` before `p001`; `src/preserves/rail.rs` loads `p002` before `p001`.
- **Errors:** canonical `MoltenError`/`Result` live in `crates/molten-node-host/src/error/mod.rs`; `src/error/mod.rs` only re-exports them. Reuse `FabricPortError`/`FabricPortResult<T>` and subsystem error types (the repository has one Snafu derive). Converting a `FabricPortError` keeps its class as `Failure::Classified`; preserve failure class/phase and uncertainty until outer-boundary conversion, and branch on `Failure::class()`, not on message text.
- **Injection/authority:** use small port traits and explicit `*Input` values; select live/simulation implementations in shells. Ongoing I/O uses `NodeStateRoot`, namespace capabilities, and typed store roots, not reconstructed ambient paths. A parsed reference is not authorization.
- **Async/state:** build Tokio runtimes and `block_on` at imperative boundaries; keep live I/O/spawns/timers out of pure cores. Preserve preview/check/commit-or-rollback semantics, explicit logical/RNG state, deterministic iteration (`BTreeMap`/`BTreeSet` where established), and canonical snapshot projections.
- **Style/naming:** nightly rustfmt, 120-column code, item-granular imports grouped Std/External/Crate; follow `*Input`/`*Outcome`/`*Issue`, typed-reference, and predicate-boolean patterns. Repair Octet findings instead of disabling lints. Import/bool codemods support `--dry-run`; inspect limitations. The burn-down script can mutate config and publish—it is not a read-only check.
- **Traceability:** link actual requirements with `// r[impl molten.<requirement>]` and `// r[verify ...]`. `tools/tracey/inherited_debt_guard.rs` rejects debt drift/dangling references; do not expand baselines to conceal missing coverage.

## Important Files

| File | Role |
| --- | --- |
| `src/lib.rs`, `src/parts/lib/p000/body.rs` | Physical/public module maps and core/prelude/error exports. |
| `src/main.rs` → `src/main/root.rs` → `src/main/root/command.rs` | Synchronous entrypoint, Clap dispatch, included command definitions. |
| `Cargo.toml`, `flake.nix` | Workspace/binaries/features/dependencies/Octet scope; Nix builds, apps, shell, and checks. |
| `rust-toolchain.toml`, `rustfmt.toml`, `clippy.toml`, `dylint.toml` | Compiler/source-policy settings; Octet has no disabled lints. |
| `.config/nextest.toml`, `tests/evidence-matrix.ncl` | Selection/timeouts/retries and traceability authoring data. |
| `.pre-commit-config.yaml`, `.github/workflows/reproducible-dependencies.yml` | Hooks and CI's `nix flake check` command. |

Start with [docs/README.md](docs/README.md). Read `docs/architecture.md`, `docs/distributed-system-fabric.md`, and `docs/modularity-boundaries.md` for ownership; `docs/fabric-port-ownership.md` and `docs/node-state-filesystem-authority.md` for effects. Runtime/dataspace changes must update architecture documentation. World-state changes follow the matching `docs/world-*.md` protocol. Companion articles and discrepancy notes are not requirement changes or approved exceptions.

## Runtime/Tooling Preferences

- **Pinned tools:** Rust edition 2024/resolver 3, `nightly-2026-05-26`; nextest ≥ `0.9.136`; Nickel CLI `1.17.0` plus the embedded cohort in `docs/nickel-toolchain.md`. Use the Nix shell for tests/lints. Octet has a separately pinned producer toolchain; ambient `cargo-octet` is not provenance evidence.
- **Hosted Wasm:** use the manifest-selected Wasmtime cohort and `wit/molten-component-runtime/`; do not add `wasm32-unknown-unknown` cross-builds or assume shell CLI versions equal library versions.
- **Optional features:** `chaoscontrol-conformance`, `component-rpc*`, `content-store-object-storage`, `doltlite-oracle`, `executable-extents`, `job-dag-construction`, `marble-object-store`, `profiler*`, `spacewasm-pilot`, `world-snapshot-vm-cohort`. No unqualified `--all-features` baseline; defaults do not cover optional backends. `checks.feature-matrix` compiles each alone (adding a feature means listing it in `nix/feature-matrix.nix`). Profiling is platform-scoped and diagnostic-only.
- **Dependency updates:** coordinate the release profile, Cargo manifest/lock, Nix input/lock, `crate-hashes.json`, both unit2nix plans (`build-plan.json`, `release-policy-build-plan.json`), and the per-kernel no_std plans under `nix/no-std-kernels/` (`scripts/no-std-kernel-plans.sh`). Follow [the pin procedure](docs/reproducible-dependencies.md#updating-pins): hash with `scripts/git-source-hashes.sh` before regenerating plans; never hand-edit locks or let unit2nix invent Git-source hashes. Private inputs need authentication; sibling overrides are development-only, not release identities.
- **Upstream inputs:** follow `THIRD_PARTY_LICENSES.md`/`license-policy.tsv`, preserve notices, and re-review changed vendor versions/checksums. Aspen `main` is a clean-room requirements/conformance reference, not permission to copy implementation, comments, or fixtures without compatible relicensing.

## Testing & QA

- **Frameworks:** synchronous `#[test]`, bounded Hegel properties (`#[hegel::test(test_cases = N)]`, `tc.draw(...)`), Tokio tests for async shells. CLI suites run the real binary and assert canonical receipts, not only stdout. Add meaningful deny/boundary cases, not incidental source-text tests.
- **Selection/determinism:** `ci` and `deterministic` select every workspace member (`molten`, `molten-core`, `molten-node-host`, `molten-release-policy`, and the no_std kernel crates); `no-std-kernels` selects only the kernel crates; `fast-core`, `harness`, `cli`, and `distributed-simulation` are name-filtered profiles scoped to package `molten`, not all workspace packages. Inspect filters. CI/deterministic profiles use zero retries and fail flaky results; `exploratory` alone retries and is diagnostic. A `vm-platform` name does not prove VMs ran. A new `#[ignore]` needs an entry in `config/testing/ignored-tests.toml` (same-host prerequisites need a rail that runs it).
- **Test authority:** use `TestWorkspace::new(label)` with narrow typed roots, or `ProcessWorkspace` for path-oriented processes; retain guards through async/process work. Never clean directories by PID/prefix inference. Follow `docs/test-workspace-authority.md`. `tests/src/test/support.rs` is a live bridge into `src/test/parts/support/`; do not delete the nested mirror indiscriminately.
- **Fixtures/replay:** compare canonical event/receipt/final-state refs. `tests/fixtures/fabric-boundary/` is frozen; changes require an approved versioned boundary change. `examples/*.preserves` feed the CLI harness. DoltLite needs its feature, ignored-test selection, and the Nix-built cohort; `checks.feature-matrix` runs it.
- **Evidence:** changed/evidence requirements need positive and negative coverage or a reviewed exemption; matrix fixture refs/logs/JUnit are not recorded execution. Follow `docs/proof-workflow.md` and `docs/distributed-testing.md`. Before behavioral integration, run focused tests, formatting, Clippy, Octet, applicable Cairn strict validation, and required Nix rails. Prose-only changes use source/command review and document-link/structure checks under the documented exemption. Report only checks actually run.

## Cross-Repo Rising-Tide Mandate

- **Never work around upstream bugs locally — fix them upstream:** Whenever an experiment, workflow, or integration uncovers a bug, missing primitive, performance bottleneck, or ergonomic gap in any of our repositories (`OnixResearch/*`, `onixcomputer/*`, `brittonr/*` — including `lattice`, `kiln`, `mneme`, `cairn`, `vein`, `octet`, `noble-lang`, `onix-core`, `OnixOS`, `rsi-lab`, and all `*-lab` repos), spawn a dedicated swarm worker (with a narrow Kiln claim) to fix it upstream in that repository with regression tests and merge to `main`, then immediately update the consuming repository and verify end-to-end.
- **No silent local workarounds:** Do not leave permanent monkey-patches or copy-pasted fallbacks in one repo for defects that belong in another owned repo; every improvement compounds across the entire ecosystem (*rising tides raise all ships*).

## Lattice-First Orchestration Mandate

- **Orchestrate multi-step & multi-lab workflows in Lattice (`*.ncl`), not Python or Bash glue:** Whenever a workflow chains two or more stages, invokes multiple `OnixResearch/*-lab` or fleet binaries, fans out parallel checks/arms, or branches on pass/fail/promotion gates, author and run it as a typed **Lattice Nickel DAG (`*.ncl`)** via `lattice` (calling compiled Rust CLIs directly from Lattice nodes, using native `Condition`, `Merge(All)`, and `Merge(First)` edges) rather than writing sequential Python or Bash orchestrator scripts.
- **Keep leaf helpers thin and atomic:** Python or shell scripts are strictly for single-node atomic compute/adapters (e.g., thin JSON formatting, GPU worker kernels, or single-stage unit logic), never for multi-stage pipeline orchestration, ad-hoc retry loops, or stringing together multiple lab tools.
- **Fix Lattice upstream when orchestration hits a gap:** If a workflow cannot be expressed cleanly in Lattice (e.g., missing node policy, timeout/resume behavior, or conditional merge edge case), apply the **Cross-Repo Rising-Tide Mandate** — fix it upstream in `OnixResearch/lattice` with regression tests and merge to `main` instead of falling back to Python/Bash orchestration.
