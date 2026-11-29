## Why

OnixOS change `molten-node-vm` records (`evidence/blocked.json`) that the packaged `molten node serve` failed reading `/Cargo.toml` while building a synthetic build-gate receipt. That synthetic startup path no longer exists: normal startup now admits only an authenticated source binding (`src/node/source-binding/`) and never reads the working directory. Reproducing against `nix build .#packages.x86_64-linux.molten` from an empty directory confirms that startup now denies with `source-gate-trust.json does not exist` and reads no `Cargo.toml`.

The working-directory read survives one layer further in. Every Octet source-gate consumer that runs inside a packaged node, such as the node control gate (`src/node/daemon/dispatch/gating.rs`), remote job admission, upgrade planning and rewrites, calls `validate_octet_source_gate`, and that function derived the expected Octet configuration from `./Cargo.toml` and `./dylint.toml` in the process's working directory. A packaged node's unit runs from its state root (`nix/modules/molten.nix`) or `/`, so every such validation denied with `cannot derive current Octet workspace metadata`, even for a correct receipt. The repository's own VM fixtures work around this by setting the unit's `WorkingDirectory` to the source tree. The OnixOS adapter worked around the older variant with a fake workspace manifest, and OnixOS will not admit that workaround.

## What Changes

- Source-gate validation and the test-only clean gate fixture derive the expected Octet configuration and profile hashes from the root `Cargo.toml` and `dylint.toml` compiled into the executable, the workspace it was built from. They no longer read the working directory.
- The workspace-evaluation commands (`test octet gate`, warning baselines, remediation plans), which evaluate a local Octet run under `target/octet`, still observe the live workspace.
- Fail-closed behaviour is unchanged. A packaged node without an authenticated source binding still denies startup before it writes any lifecycle evidence, and a gate receipt for a different Octet configuration still denies at every consumer.

## Impact

- **Files**: `src/octet/parts/gate/{p002,p004,p007,p010}/body.rs`, `tests/cliharness.rs`, `tests/parts/cliharness/p030/body.rs`, `flake.nix` (exports the existing VM guest profile as `packages.<system>.molten-guest-runtime-binding`), `docs/node-state-filesystem-authority.md`, `docs/nixos-service-module.md`.
- **Testing**: packaged-style CLI regressions run outside a repository (startup denial without trust or with self-selected trust; node-control-gate validation that passes for a matching receipt and denies a foreign configuration); the existing Octet gate unit and job DAG parity suites; workspace Clippy; Octet; strict Cairn validation.
- **Non-claims**: this establishes no producer authenticity, signing authority or production admission. A packaged node still needs an operator-selected signed source binding to start.
