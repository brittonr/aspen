## Context

`validate_octet_source_gate` (`src/octet/parts/gate/p004/body.rs`) checks a strict Octet gate receipt's `config-hash` and `profile-hash` against the hashes derived from the root `Cargo.toml` and `dylint.toml`. The configuration hash covers every byte of the root `Cargo.toml`, not just its `[workspace.metadata.octet]` table. It took those files from `capture_workspace`, an ambient read of the process working directory. The consumers include node startup in scan mode, the node control gate, remote job admission, upgrade planning, rewrites and release promotion. Only the node control gate and scan-mode startup run inside a node; the others are separate CLI processes. A deployed node has no checkout in its working directory, so the in-node consumers denied there. Authenticated normal startup (`src/node/source-binding/mod.rs`) already validates the produced gate with `validate_produced_octet_gate_receipt`, which reads no workspace, so the defect appeared only after startup.

Release promotion (`src/operator/parts/dogfood/p004/receipts.rs`) differs from the other consumers. It runs from the candidate source root, and its source-closure check re-reads that tree, including the candidate's `Cargo.toml`, `dylint.toml` and `Cargo.lock`. It asks whether a receipt covers the candidate, not the code that is running.

## Decisions

### Decision: In-node and admission consumers bind the workspace the executable was built from

**Choice:** `built_workspace()` (`src/octet/parts/gate/p010/body.rs`) returns a snapshot over `include_str!` copies of the root `Cargo.toml` and `dylint.toml`. `validate_octet_source_gate` and the test-only clean gate fixture use it. Its callers are the node control gate, scan-mode startup, remote job admission, upgrade planning and rewrite upgrade plans. The test-only `manifest_override` pin still replaces both the live and the built files for parity pins.

**Rationale:** the question these consumers ask is whether a gate receipt covers the Octet configuration of the code that is running. The configuration the executable was compiled from answers that exactly, with no ambient authority. Before this change the answer depended on the caller's working directory. Cargo already rebuilds the root crate when its manifest changes, and `include_str!` tracks `dylint.toml`, so the embedded copy cannot drift from the compiled code. The Nix package source is the whole repository, so both files exist at build time.

### Decision: Release promotion binds the candidate root it names

**Choice:** `validate_octet_candidate_source_gate` validates against `capture_workspace_in(candidate_root)`, a snapshot of the candidate root's own `Cargo.toml` and `dylint.toml`. `verify_release_promotion_octet_receipt` calls it with the same `candidate_root` its source-closure check reads. The test-only candidate gate fixture takes the configuration root separately from the closure root, so tests can mint a closure-matching receipt for another configuration.

**Rationale:** promotion judges the candidate, not the promoter. Its closure check already pins the candidate's root manifests, so validating the configuration against the promoter's built manifests added no protection. It did deny a correct, closure-matching receipt whenever the promoting `molten` was built from different root manifests, for example after a dependency bump. Taking both checks from one tree makes them agree. Requiring a promoter built from the candidate was the alternative; it ties promotion to rebuilding `molten` for every candidate and adds nothing the closure does not already bind.

### Decision: Workspace-evaluation commands keep the live workspace

**Choice:** `evaluate_octet_gate`, `build_octet_warning_baseline` and `check_octet_warning_baseline` still read the working directory.

**Rationale:** those commands evaluate a local Octet run (`target/octet`) produced from the working-directory workspace. The startup producer (`nix/startup-source-binding.nix`) runs them from the immutable source with a candidate built from that same source, so the two snapshots are byte-identical there.

### Decision: Fail-closed startup contract is unchanged

**Choice:** missing or self-selected source trust still rejects startup before any lifecycle write, as the accepted node-runtime requirements for independent producer authentication and real gate evidence demand. This change adds no synthetic receipt and no fallback.

**Rationale:** the startup receipt contract records a denial without minting startup evidence. Writing a deny `startup-receipt.preserves` for an unauthenticated executable would contradict the requirement that a rejected startup preserve the lock and prior evidence.

## Risks / Trade-offs

- A binary validating receipts produced for a different Octet configuration now denies at the built-workspace consumers, even when the caller's working directory holds that other configuration. This is intended: the receipt must cover the running code.
- Release promotion still reads its working directory, because that is the candidate it names. Running it from the wrong directory makes the closure and configuration checks deny together rather than silently admitting another tree.
