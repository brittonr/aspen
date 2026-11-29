## Phase 1: Implementation

- [x] [serial] Reproduce the OnixOS `molten-node-vm` blocker against `nix build .#packages.x86_64-linux.molten`, run from an empty directory, and locate every remaining working-directory workspace read on the packaged node path. r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
  - Corrected premise: the synthetic startup receipt from the OnixOS evidence (producer `c56b2b18`) is gone. At `9065a4fa8`, packaged `node init`/`node run`/`node serve` from an empty directory deny with `node state file source-gate-trust.json does not exist`, and strace shows no `Cargo.toml` or `dylint.toml` access.
  - The surviving read: the same packaged binary validating a gate for `node-control-gate` from an empty directory calls `openat2(…, "Cargo.toml") = -ENOENT` and denies with `cannot derive current Octet workspace metadata`. Every `validate_octet_source_gate` consumer is affected: node control gate, remote job admission, upgrade planning, rewrites, release promotion, and scan-mode startup. `nix/modules/molten.nix` runs the node from its state root, and the repository VM fixtures work around the read by running from the source tree.
- [x] [serial] Bind `validate_octet_source_gate` and the test-only clean gate fixture to the executable's built `Cargo.toml` and `dylint.toml`, and keep the workspace-evaluation commands on the live workspace. r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
- [x] [serial] Add packaged-style CLI regressions that run outside a repository: startup denial without trust and with self-selected trust, a node-control-gate validation pass, and a foreign-configuration denial. r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
  - `tests/parts/cliharness/p030/body.rs`: `packaged_node_startup_outside_repository_denies_without_authenticated_source_gate` and `packaged_source_gate_validation_outside_repository_binds_built_workspace`.
- [x] [serial] Document the packaged-node deployment inputs (package attribute, signed binding, trust file, state root and working directory) in the node-state authority contract and the operator runbook. r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]
  - `docs/node-state-filesystem-authority.md` (startup source evidence) and `docs/nixos-service-module.md` (packaged consumers without the module). `flake.nix` now also exports the VM guest profile as `packages.<system>.molten-guest-runtime-binding`; it was previously internal to the VM checks.
- [x] [serial] Run focused tests, workspace Clippy, Octet, the no-std plan check, the touched Nix package, and strict Cairn validation. r[molten.octet_source_gate_receipt_validation.spec.built_workspace_identity]

## Verification (2026-11-29, bind-source-gates-to-built-workspace)

- `aremote 'cargo test -p molten --test cliharness packaged_'`: 2 passed. With `validate_octet_source_gate` temporarily restored to `capture_workspace()`, `packaged_source_gate_validation_outside_repository_binds_built_workspace` failed, so the regression fails on the old behaviour. The fix was then restored.
- `aremote 'cargo test -p molten --lib -- source_gate gate_fixture pinned_manifest dropped_pin octet_gate parity::'`: 90 passed. This includes the job DAG parity pins that hash the root files.
- `aremote 'cargo test -p molten --lib -- daemon_core::'`: 79 passed. `aremote 'cargo test -p molten --lib -- upgrade'`: 12 passed.
- `aremote 'cargo clippy --workspace --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet'`: `Status: clean`, 0 findings, 0 warnings, 0 errors.
- `aremote 'MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check'`: exit 0.
- `anix build .#checks.x86_64-linux.cairn-validate-strict .#checks.x86_64-linux.inherited-tracey-debt`: both pass. Tracey reports covered=730 and dangling=0.
- `cairn validate --strict` and `cairn gate proposal|design|tasks bind-source-gates-to-built-workspace`: pass.
- `anix build .#packages.x86_64-linux.molten` gave `/nix/store/3xz5azld94xdv0lyvf0nlpw6l9rdlvz3-rust_molten-0.1.0`. This was compared under strace from an empty directory against `9065a4fa8`'s `w72zcf9m…-rust_molten-0.1.0`:
  - old binary, `test octet source-gate validate --consumer node-control-gate`: `openat2 "Cargo.toml" = -ENOENT`, with the workspace-metadata diagnostic;
  - new binary, same command: no `Cargo.toml`/`dylint.toml` access and no diagnostic, and the malformed receipt still denies;
  - new binary, `node run`: denies on missing trust with zero workspace reads, and writes no startup receipt.
- `anix build .#packages.x86_64-linux.molten .#packages.x86_64-linux.molten-guest-runtime-binding` passed in 49 minutes, built from the tree before the last doc-only edits. Store paths change with any later source edit.
  - The full binding producer's in-build `molten test octet gate` passed (receipt `blake3:004e7383…`).
  - The guest output is `/nix/store/gz214pzn0q9q3g2wz0sbqh4fwqi909f9-molten-guest-runtime-binding-v1`. Its `bin/molten` is byte-identical to the candidate `3xz5azld…-rust_molten-0.1.0/bin/molten`.
  - From an empty directory, that executable validated the produced `gate-receipt.preserves` for `node-control-gate` with decision `pass`. The `9065a4fa8` packaged binary denied the same receipt from the same directory.
