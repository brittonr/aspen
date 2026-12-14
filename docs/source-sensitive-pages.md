# Source-sensitive documentation pages

This is a bounded review aid, not a second specification registry. A page in
this table makes behavioral claims tied to named source. When a change touches
one of the listed source paths, review the page in the same change, or record in
the change/evidence why the page still matches. Link checks and source review do
not prove behavioral claims; the checked-in implementation and tests remain the
authority.

| Page | Primary source to re-read | Verification |
| --- | --- | --- |
| [Prolly semantic-state map](prolly-semantic-state-map.md) | `crates/molten-core/src/prolly_map/operations.rs`, `crates/molten-core/src/prolly_map/tree/build.rs`, `crates/molten-core/src/prolly_map/diff.rs` | `cargo test -p molten-core --lib prolly` |
| [History-independent semantic maps](technical/world-state/history-independent-semantic-maps.md) | `crates/molten-core/src/prolly_map/`, `crates/molten-prolly-map/src/service.rs` | Focused Prolly tests plus the retained benchmark profile |
| [Fabric transport sessions](fabric-transport-session-runtime.md) | `crates/molten-core/src/fabric_transport/`, `crates/molten-fabric-transport/src/cross_process/` | Focused transport tests and the declared loopback profile |
| [Node state filesystem authority](node-state-filesystem-authority.md) | `src/node_state/`, `crates/molten-node-host/src/` | Focused node-state tests |
| [Content-store adapter](content-store-adapter.md) | `crates/molten-core/src/content_store_adapter/`, `src/content_store_adapter/` | Focused content-store tests |
| [NixOS VM executable faults](nixos-vm-executable-faults.md) | `src/nixos/vm/`, `nix/vm-signed-source-check.nix` | `cargo test -p molten --lib vm_fault` plus the declared VM rail |
| [Component RPC pilot (retired)](component-rpc-pilot.md) | `crates/molten-wasm-policy-core/src/component/retired.rs`, `crates/molten-wasm-policy-core/src/tests/component.rs` | `cargo test -p molten-wasm-policy-core retired_wasmtime33_rpc_profiles_are_denied_fail_closed` and negative `cargo check --features component-rpc` |
| [SpaceWasm core pilot](spacewasm-core-pilot.md) | `crates/molten-spacewasm/src/`, `config/spacewasm/` | `cargo test -p molten-spacewasm` and `cargo check --features spacewasm-pilot -p molten --tests` |
| [Reproducible dependencies](reproducible-dependencies.md) | `Cargo.toml`, `Cargo.lock`, `flake.nix`, `flake.lock`, `config/release-dependencies/profile.ncl`, `crate-hashes.json`, both unit2nix plans | `nix build .#checks.x86_64-linux.release-dependency-profile` and `scripts/git-source-hashes.sh --check` |
| [README first workflow](../README.md#getting-started) | `src/cli/runtime/system_extension/`, `src/system_extension/` | The `readme-quickstart` flake check runs the documented fixture and status commands with the packaged `molten` binary; to review the `cargo run` path, execute it verbatim in a fresh output directory |

Related pages outside this table may still make source claims. Use the source
links in the page itself and the governing [documentation map](README.md) when a
change crosses a boundary this table does not name. The `doc-links` flake check
(`scripts/check-doc-links.py`) rejects missing local targets and anchors in the
root entry pages and `docs/`; it does not review the claims behind a link.
