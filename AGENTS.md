# Repository Guidelines

Make the requested change and verify it.

## Operational Invariants & Gate Check Playbook

Follow these invariants to pass repository gates on the first attempt without retry loops:

- **Toolchain & Formatting**: Always run `cargo fmt --all --check` and `cargo test` inside `nix develop` — the workspace requires nightly (`#![feature(peer_credentials_unix_socket)]` and nightly options in `rustfmt.toml`). Set `CARGO_TARGET_DIR=/tmp/<slug> CARGO_INCREMENTAL=0 TMPDIR=/tmp` for every Cargo invocation and delete the temporary directory on exit.
- **Push Hook (`cargo-octet`)**: Push from a detached ephemeral worktree under `~/.local/state/worktrees/brittonr/aspen/<slug>` with `LD_LIBRARY_PATH` including `zlib`'s `libz.so.1` directory (or from inside `nix develop`) and an unconditional `trap` to remove the worktree and temp dirs on exit. This prevents `cargo-octet-check` from colliding with a canonical checkout's `target` symlink or failing to load `libz.so.1`.
- **Nix Checks & Untracked Files**: Flake evaluations (`nix build .#checks...`) silently ignore untracked files. Always run `git add -A` before verifying:
  ```bash
  nix build --option builders '' --no-link \
    .#checks.x86_64-linux.license-boundary \
    .#checks.x86_64-linux.atlas-current \
    .#checks.x86_64-linux.structural-monolith-guard \
    .#checks.x86_64-linux.doc-links \
    .#packages.x86_64-linux.aspen-vault
  ```
- **Zero-Cycle Crate Extraction Checklist**: Every new workspace crate under `crates/molten-*` MUST:
  1. Declare `#![forbid(unsafe_code)]`.
  2. Have zero dependency on the root `molten` crate.
  3. Be registered in `[workspace.metadata.octet]` (`Cargo.toml`) and `license-policy.tsv`.
  4. Introduce `0` new third-party crates in `Cargo.lock`.
  5. Sync all 20 `unit2nix` build plans (`build-plan.json`, `molten-core-no-std-build-plan.json`, `release-policy-build-plan.json`, and `nix/no-std-kernels/*.build-plan.json`) with `0` `/home/brittonr` path leaks.
  6. Pass `atlas-current`, `license-boundary`, and `structural-monolith-guard`.
- **`unit2nix` `crateBin` Quirk**: Under `--workspace`, `unit2nix` builds its primary graph from `test_unit_graph`. Any workspace crate exposing a `[[bin]]` target (for example, `crates/molten-vault-shell` providing `aspen-vault`) MUST include at least one `tests/*.rs` integration test so unmodified `unit2nix` emits `crateBin` and `nix build .#packages.x86_64-linux.aspen-vault` produces `$out/bin/aspen-vault`.