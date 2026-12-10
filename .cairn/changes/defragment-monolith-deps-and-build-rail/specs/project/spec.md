## ADDED Requirements

### Requirement: Workspace uses standard Rust modules and vertical shell crates without include shards
r[molten.project.modular_crate_topology_no_include_shards] Aspen MUST eliminate all tracked `parts/**/body.rs` `include!()` file shards (across `src/` and `tests/`), non-structural `#[path = "..."]` poetic module remaps, and `compat_module!` triple-indirection aliases, and MUST decompose the monolithic root `molten` crate into six cohesive vertical shell crates (`crates/molten-transport-shell`, `crates/molten-raft-shell`, `crates/molten-dataspace-shell`, `crates/molten-runtime-shell`, `crates/molten-cli`, `crates/molten-harness`) with a published old-path-to-new-crate map, Vein structural seam checks, explicit registration in `Cargo.toml` / Octet / `flake.nix` / `license-policy.tsv`, and one-way ratchets on module size, safety-lint suppressions, and direct `std::fs::` usage outside `NodeStateRoot`.

#### Scenario: Structural CI gate passes on modular vertical workspace
- GIVEN the six vertical shell crates with standard Rust `mod` declarations and explicit workspace/Octet/license registration
- WHEN the structural guard, Vein seam check, `checks.octet-workspace`, `checks.nextest`, and `checks.ci-coverage-audit` execute
- THEN zero tracked `parts/**/body.rs` `include!()` directives and zero `compat_module!` aliases exist
- AND every workspace member compiles and executes tests with zero Octet findings.

#### Scenario: Re-introducing an include shard, compat_module alias, or ambient std::fs call fails CI
- GIVEN a candidate patch planting a `parts/**/body.rs` `include!()`, a `compat_module!` alias, or an unapproved `std::fs::` call bypassing `NodeStateRoot`
- WHEN the structural guard runs
- THEN the check fails closed and reports the offending file and line.

### Requirement: Nix checks are modularized and all twenty unit2nix plans sync via a reproducible Lattice workflow
r[molten.project.modular_nix_flake_and_fast_ci] Aspen MUST decompose the monolithic inline `checks` block in `flake.nix` into focused modules under `nix/checks/*.nix`, MUST audit tracked manifests, package identities, and build closure against an explicit inventory without requiring deletion of untracked developer-local directories or `.pi/` state, and MUST synchronize all twenty `unit2nix` build plans (`build-plan.json`, `release-policy-build-plan.json`, `molten-core-no-std-build-plan.json`, and all 17 `nix/no-std-kernels/*.build-plan.json`) through a reproducible Lattice workflow (`workflows/sync-build-plans.ncl`) run via pinned `lattice`, isolated `data_dir`, bound roots, explicit `effect_authority`, `lattice --config <config> import workflows/sync-build-plans.ncl`, `lattice --config <config> authority inspect sync-build-plans`, and `lattice --config <config> run sync-build-plans --output json`, keeping iteration, freshness barriers, and failure retention in the DAG rather than in multi-stage Bash scripts.

#### Scenario: Modular flake evaluates all checks and Lattice workflow verifies all twenty build plans from an empty store
- GIVEN the refactored `flake.nix` importing `nix/checks/*.nix` and a fresh empty isolated `data_dir` importing `workflows/sync-build-plans.ncl`
- WHEN `nix flake check` and `lattice --config <config> run sync-build-plans --output json` execute
- THEN every check derivation evaluates cleanly, all twenty plans (including `molten-core-no-std-build-plan.json`) match `Cargo.lock`, and unrelated untracked `.pi/` state is untouched.

#### Scenario: Stale build plan halts Lattice workflow without promotion
- GIVEN a modified `Cargo.lock` whose `molten-core-no-std-build-plan.json` or kernel plan was not regenerated
- WHEN `workflows/sync-build-plans.ncl` runs its freshness barrier
- THEN the failed stage halts promotion fail-closed, retains diagnostics, and identifies the stale plan path.
