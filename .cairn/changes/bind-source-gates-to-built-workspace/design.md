## Context

`validate_octet_source_gate` (`src/octet/parts/gate/p004/body.rs`) checks a strict Octet gate receipt's `config-hash` and `profile-hash` against the hashes derived from the root `Cargo.toml` `[workspace.metadata.octet]` and `dylint.toml`. It took those files from `capture_workspace`, an ambient read of the process working directory. The consumers include node startup in scan mode, the node control gate, remote job admission, upgrade planning, rewrites and release promotion. A deployed node has no checkout in its working directory, so every one of them denied there. Authenticated normal startup (`src/node/source-binding/mod.rs`) already validates the produced gate with `validate_produced_octet_gate_receipt`, which reads no workspace, so the defect appeared only after startup.

## Decisions

### Decision: Source-gate consumers bind the workspace the executable was built from

**Choice:** `built_workspace()` (`src/octet/parts/gate/p010/body.rs`) returns a snapshot over `include_str!` copies of the root `Cargo.toml` and `dylint.toml`, and `validate_octet_source_gate` and the test-only clean gate fixture use it. The test-only `manifest_override` pin still replaces both the live and the built files for parity pins.

**Rationale:** the question a consumer asks is whether a gate receipt covers the Octet configuration of the code that is running. The configuration the executable was compiled from answers that exactly, with no ambient authority. Before this change the answer depended on the caller's working directory. Cargo already rebuilds the root crate when its manifest changes, and `include_str!` tracks `dylint.toml`, so the embedded copy cannot drift from the compiled code. The Nix package source is the whole repository, so both files exist at build time.

### Decision: Workspace-evaluation commands keep the live workspace

**Choice:** `evaluate_octet_gate`, `build_octet_warning_baseline` and `check_octet_warning_baseline` still read the working directory.

**Rationale:** those commands evaluate a local Octet run (`target/octet`) produced from the working-directory workspace. The startup producer (`nix/startup-source-binding.nix`) runs them from the immutable source with a candidate built from that same source, so the two snapshots are byte-identical there.

### Decision: Fail-closed startup contract is unchanged

**Choice:** missing or self-selected source trust still rejects startup before any lifecycle write, as the accepted node-runtime requirements for independent producer authentication and real gate evidence demand. This change adds no synthetic receipt and no fallback.

**Rationale:** the startup receipt contract records a denial without minting startup evidence. Writing a deny `startup-receipt.preserves` for an unauthenticated executable would contradict the requirement that a rejected startup preserve the lock and prior evidence.

## Risks / Trade-offs

- A binary validating receipts produced for a different Octet configuration now denies, even when the caller's working directory holds that other configuration. This is intended: the receipt must cover the running code.
