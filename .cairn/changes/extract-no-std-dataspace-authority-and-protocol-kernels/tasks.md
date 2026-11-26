# Tasks

- [ ] [depends:extract-no-std-preserves-packed-kernel] [serial] Extract `crates/molten-dataspace-core` (`#![no_std]` + `alloc`) from `src/runtime/{dataspace,vat,predicates,turn,envelope,spine}` atop `molten-preserves-core`, removing `parts/**/body.rs` shards and keeping Syndicate/`IOValue` bridges in `src/runtime/`. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
- [ ] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-capability-authority-core` (`#![no_std]` + `alloc`) from `src/capability/`, `src/authority/`, and `src/effects/` atop `molten-preserves-core`. r[molten.authority.no_std_capability_authority_kernel]
- [ ] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-protocol-session-core` (`#![no_std]` + `alloc`) from `src/protocol/{session,sans/io}` atop `molten-preserves-core`. r[molten.fabric_transport.no_std_protocol_session_kernel]
- [ ] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-service-fsm-core` (`#![no_std]` + `alloc`) from `src/service/`, `src/node/service/fsm.rs`, `src/node/profile/`, and `src/lifecycle/` atop `molten-preserves-core`. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels]
- [x] [depends:extract-no-std-preserves-packed-kernel] [parallel] Extract `crates/molten-coordination-core` (`#![no_std]` + `alloc`) from `src/coordination/` and the pure transition core of `src/raft/control/`, leaving Redb storage in `src/raft/control/`. r[molten.coordination.no_std_coordination_and_registry_kernel]
- [ ] [serial] Register all five crates in `Cargo.toml`, `[workspace.metadata.octet]`, `.config/nextest.toml`, `flake.nix` (`no_std` compile gates + tests), and `build-plan.json`, verifying canonical packed byte parity across existing suites. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels] r[molten.authority.no_std_capability_authority_kernel] r[molten.fabric_transport.no_std_protocol_session_kernel] r[molten.coordination.no_std_coordination_and_registry_kernel]
- [ ] [serial] Update `docs/architecture.md` and `docs/modularity-boundaries.md`, then run focused suites, Clippy, workspace Octet, Nix checks, and strict Cairn validation. r[molten.runtime_spine.no_std_dataspace_and_service_fsm_kernels] r[molten.authority.no_std_capability_authority_kernel] r[molten.fabric_transport.no_std_protocol_session_kernel] r[molten.coordination.no_std_coordination_and_registry_kernel]

## Verification (2026-11-26, molten-coordination-core)

- Task 5 is complete. `molten-coordination-core` is registered in `Cargo.toml`, `[workspace.metadata.octet]`, `.config/nextest.toml`, `flake.nix`, `license-policy.tsv` and `scripts/no-std-kernel-plans.sh`. Task 6 stays unchecked for the other four crates.
- **Root shell:** `src/coordination/mod.rs` mounts `facade`, `pacing` (live clock), `rebasing` (basis transitions), `golden` and `tests`. The `parts/mod/p0*` shards and `kernel.rs` are deleted. `src/raft/control/` keeps the Redb store, the text command screen and the `Failure` conversion.
- **Callers changed** (the `IOValue` → `PackedValue` type change):
  - `src/cli/workflow/coordination/{io.rs,ops.rs}`;
  - `src/cli/workflow/job/schedule.rs` and `src/cli/workflow/job/schedule/{run.rs,phase.rs,output.rs}`;
  - `src/cli/runtime/raft/io.rs` and `src/delivery/parts/idempotency/p000/body.rs`;
  - `src/main/tests/ops/misc/coordination.rs` and `src/main/tests/job/job-worker.rs`.
  - Ledger, catalog-MCP and text output go through the `preserves_rail` IOValue bridge.
- **Golden parity:** `src/coordination/golden.rs` (the fixture and the full-primitive scenario) and `src/raft/control/golden.rs` (the control registry) build values with `molten_preserves_core::build`. Both pass against the constants captured from the pre-extraction `IOValue` code at 524d3e08a.
- **Security tests:** these pass inside the root `coordination` filter below:
  - live-clock admission: `production_constructors_accept_only_live_clocks`, `live_coordination_clock_samples_a_non_regressing_node_monotonic_basis`, `mismatched_basis_or_regressing_clock_sample_is_denied`, `extreme_clock_samples_are_denied_and_leases_stay_representable`;
  - leases never extend across a clock rebase: `clock_transition_accepts_only_a_live_clock_and_repeated_recreation_never_extends_leases`, `recreate_clock_three_times_without_extending_leases`;
  - unauthorized mutations are denied: `hostile_mutations_do_not_expire_a_live_lock_but_the_clock_expires_an_idle_one`, `lock_acquire_release_stale_fencing_and_duplicate_are_receipted`, `local_stale_reads_are_labeled_and_cannot_authorize_mutations`, `coordination_engine_epoch_gate_denies_stale_or_inactive_consensus_evidence`, `coordination_rejects_malformed_content_refs`.
  - In `src/raft/control/tests.rs`, which runs under the `quorum::` filter because `src/raft/control` is mounted as `quorum`: `actor_messages_and_missing_authority_do_not_append`.
  - The kernel tests and Hegel properties are listed under `r[verify molten.coordination.no_std_coordination_and_registry_kernel]`.
- **Octet tool quirk:** the installed `cargo-octet` treats any source path with a `registry` component as generated or vendored source, so it reports nothing for those files. The upstream `octet` source no longer does this. The kernel's control registry therefore lives in `src/roster/`, mounted as the hidden `roster` module and republished by `compat_module!(registry, roster)`, so `molten_coordination_core::registry::*` paths are unchanged. No root `src/**/registry/**` file was touched by this extraction.
- **Octet fixes:**
  - `invalid!` is defined in `lib.rs` before every module and called through textual macro scoping. The `pub(crate) use invalid;` re-export is removed.
  - The `roster/` submodules are mounted under names their items do not repeat.
  - Imports are qualified with `scripts/octet-qualify-imports.rs`.
- **Manifest change:** `molten-preserves-core` is now depended on with `default-features = false`, which the flake's plan/manifest agreement check requires.
- `aremote 'cargo octet check --artifact-dir /tmp/octet-coord3'`: Status clean, 0 findings across the workspace. Before the rename it reported 706 findings, all in `roster/**`.
- `aremote 'cargo test -p molten-coordination-core'`: 42 passed, 0 failed.
- Root suites: `aremote 'cargo test -p molten --lib --bins -- orchestration:: coordination raft_control coordination_delivery fabric_time golden quorum::'` gave lib 118 passed and bin 3 passed, 0 failed. The earlier partial run recorded 119; root `src/` was not changed in this pass.
- CLI tests:
  - `aremote 'cargo test -p molten --bin molten -- cli_job_dag_commands_work cli_coordination_commands_work cli_raft_commands_work cli_delivery_idempotency_commands_work'`: 4 passed. These tests live in the binary's tests, not in `cliharness`; `--test cliharness cli_job_dag_commands_work` matches 0 tests.
  - `aremote 'cargo test -p molten --test cliharness -- node_control job'`: 2 passed, 1 ignored (`cli_node_control_ingress_build_publish_deliver_work` needs provisioned `MOLTEN_TEST_SOURCE_TRUST` producer output).
- Clippy: `aremote 'cargo clippy --workspace --all-targets -- -D warnings'` and the same command with `--features test-fixtures` are both clean.
- Lockfile and plans:
  - `aremote 'cargo metadata --format-version 1'` followed by `apull Cargo.lock` left `Cargo.lock` unchanged.
  - Regenerated with `unit2nix --workspace`, the release-policy plan, `unit2nix -p molten-core --no-default-features --features executable-extents`, and `scripts/no-std-kernel-plans.sh`. The changes are input hashes, plus the `test-fixtures` feature on `molten-coordination-core` in `build-plan.json`. The root `molten` package forwards that feature, and the plan already resolves `molten` with it.
  - `scripts/no-std-kernel-plans.sh --check` exits 0.
- `anix build -L .#checks.x86_64-linux.molten-coordination-core-no-std .#checks.x86_64-linux.license-boundary`: both built; the no_std test run passed 42.
- `cairn validate --root . --policy …/cairn-policy.json --strict`: valid.
