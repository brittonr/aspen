# Tasks

- [ ] [serial] Update `src/operator/parts/dogfood/p004/body.rs` so `release-promote` validates canonical Octet and Cairn receipts and denies placeholder strings, with positive and negative unit/CLI tests. r[molten.evidence_gates.release_promote_requires_canonical_receipts]
- [x] [serial] Remove `--claimed-decision` pass minting from `molten test nixos-vm shard-run`, move synthetic shard fixture checks out of `checks.nixos-vm-*`, and add negative tests rejecting unverified synthetic inputs. r[molten.evidence_gates.vm_shard_derived_decision_only]
- [ ] [serial] Rename unsigned startup denial VM check in `flake.nix` accurately, wire a real multi-node VM execution check, and update `AGENTS.md` and `docs/distributed-testing.md`. r[molten.evidence_gates.flake_checks_canonical_non_circular]
- [ ] [serial] Replace self-copy `deterministic-drift-gate`, disposable `requirement-traceability-gate`, and stdout/`journalctl` `grep` gating in `flake.nix` with canonical receipt verification over real Aspen outputs. r[molten.evidence_gates.flake_checks_canonical_non_circular]
- [ ] [serial] Clean up `tests/evidence-matrix.ncl` to eliminate sequential placeholder hashes, remove 10-row aliasing of one `--ignored` test, and align all requirements mapped in `config/capability-report/capabilities.json`. r[molten.testing.evidence_matrix_native_producers]
- [ ] [parallel] Implement native execution producers for the locally runnable product capabilities in `config/capability-report/capabilities.json` (durable state recovery, effect uncertainty, cross-process transport, world replay/promotion/restore, control-plane failover) with positive/negative tamper controls. r[molten.testing.evidence_matrix_native_producers]
- [ ] [serial] Run focused unit/CLI suites, workspace Octet, Clippy, and strict Cairn validation after all gate repairs. r[molten.evidence_gates.release_promote_requires_canonical_receipts] r[molten.evidence_gates.vm_shard_derived_decision_only] r[molten.evidence_gates.flake_checks_canonical_non_circular] r[molten.testing.evidence_matrix_native_producers]

## Verification (2026-11-26, tasks 1–4)

Commands, run from the worktree on leviathan:

- `aremote 'cargo test -p molten --lib -- machine:: pilot:: quality::'`: 72 passed, 0 failed. Covers the dogfood (`pilot::`), Octet gate (`quality::`) and VM (`machine::`) suites, including the new receipt, shard and aggregate tests.
- `aremote 'cargo test -p molten --test cliharness -- dogfood nixos_vm release'`: 7 passed, 0 failed.
- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean.
- `aremote 'cargo octet check --artifact-dir target/octet-eg'` and `cargo octet check -p molten --artifact-dir target/octet-eg-lib -- --lib`: both `Status: clean`, 0 findings. The startup cohort's strict-ci gate also passes on this tree (`octet gate pass receipt=blake3:00cae1ab…`).
- `cairn validate --strict` with the sibling policy: `valid=true`, no issues.
- `anix build .#checks.x86_64-linux.deterministic-drift-gate`: built. Two independent traceability scans of the real spec tree agree (`decision=pass`), and the mutated real spec denies (`decision=deny`).
- `anix build .#checks.x86_64-linux.requirement-traceability-gate`: built. Actual unit-test executions give positive receipts (pass) and actual CLI denials of synthetic VM inputs give negative receipts (deny) for `molten.testing.vm_shard_scope.{synthetic_metadata_boundary,aggregate_scope_denial}`. The real-tree scan reports `decision=pass covered=2`; removing the negative receipt gives `decision=deny missing-negative=1`; an absent requirement ID errors.
- `anix build .#checks.x86_64-linux.nixos-vm-unsigned-startup-denial`: built. Both VMs fail closed with no source trust and no lifecycle receipts, and a direct `molten node run` exits non-zero with no startup receipt. No `journalctl` grep remains.
- `anix build .#checks.x86_64-linux.dogfood-local-node`: not completed. Its `checks.nextest` dependency failed on a shared Hegel failure outside this change: `blocks::semantic_store::tests::hegel_chunk_store_determinism_range_resumable_and_no_dangling` (timeout or failure) and, on one run, `transforms::tests::hegel_preview_apply_consistency_and_path_stability`. This check re-runs once that root fix lands.

Task 1 stays unchecked until `dogfood-local-node` builds with the real Octet and Cairn receipts. The code, unit and CLI tests are verified. Task 3 stays unchecked until `checks.nixos-vm-multinode`, the signed two-node execution, has built. Task 4 stays unchecked only for the rebuilt `dogfood-local-node` stdout gates; the drift and traceability gates and the `journalctl` removal are built.

## Verification (2026-11-26, review fixes for tasks 1–4)

Review findings were fixed in code, with positive and negative regression tests:

- **Cairn receipt.** `release-promote` now takes a `release-cairn-validation-v1` binding, written by `molten dogfood cairn-validate`, which runs `cairn validate --strict`. The binding records strict mode, the policy digest, the receipt JSON and a BLAKE3 digest of every validated document. Promotion denies when `receipt_hash` is missing or does not recompute, when mode is not strict, when a bare JSON receipt is supplied, and when any document differs from the candidate (same spec paths with different contents).
- **Octet receipt.** The gate fingerprint now binds a source closure over the object-corpus paths plus `Cargo.toml`, `Cargo.lock` and `dylint.toml`. `release-promote --octet-object-corpus` recomputes that fingerprint over the candidate, so a changed `src/main.rs` denies.
- **Shard identity, reuse, children and transport (`shard-run.v2`).**
  - Each node's identity receipt must bind its startup.
  - Identity and lifecycle receipts reused across nodes deny.
  - An undecodable child decision is a typed denial.
  - A multi-node shard requires a verified live A-to-B send/receive pair (`--transport-receipt`).
- **Aggregate.** It recomputes each shard's derivation ref and checks. It denies, with typed diagnostics, legacy layouts, records carrying `claimed-decision` or `scenario-fixture`, forged records and inconsistent records.
- **VM rail.**
  - The rail now uses a real `--send` from node_a to node_b's live listener.
  - It now uses the runtime-only guest binding profile (`nix/guest-runtime-binding.nix`) instead of the full binding.
  - A negative now checks that a mismatched binding selection denies startup.

Commands run on leviathan after the Clippy and Octet fixes:

- `aremote 'cargo clippy -p molten --all-targets -- -D warnings'`: clean.
- `aremote 'cargo test -p molten --lib -- machine:: pilot:: quality::'`: 73 passed, 0 failed.
- `aremote 'cargo test -p molten --test cliharness -- dogfood nixos_vm release'`: 7 passed, 0 failed.
- `aremote 'cargo octet check --artifact-dir target/octet-egf2'`: `Status: clean`, 0 findings.
- `anix build -L .#checks.x86_64-linux.deterministic-drift-gate`: built. The real tree scans `decision=pass`; the mutated spec scans `decision=deny`.
- `anix build -L .#checks.x86_64-linux.nixos-vm-unsigned-startup-denial`: built.
- `anix build -L .#checks.x86_64-linux.requirement-traceability-gate`: built. The first run failed because the gate still named the renamed aggregate test. The gate now names `vm_aggregate_admits_only_derived_shards` and passes a per-test target file. Removing a negative receipt still denies with `missing-negative=1`.
- `AREMOTE_TIMEOUT=14000 anix build -L .#checks.x86_64-linux.nixos-vm-multinode`: rerun after the mantle source output was copied to leviathan.
  - Under the runtime-only guest profile, both VMs admitted their signed binding and published identity, startup, health, control-loop and heartbeat receipts.
  - A trust selection naming another binding was denied before startup (`source binding admission denied: StaleSelection`).
  - The first run then hung: the backgrounded listener kept the driver's shell open. The listener now runs as a `systemd-run` transient unit.
  - The rerun failed closed because node_a's send never reached node_b. Node_b's live ticket advertises only `ip:127.0.0.1:42222`, because `live_gossip_endpoint` (`src/node/parts/daemon/p025/body.rs`) binds `Ipv4Addr::LOCALHOST` with relays disabled. After its 30-minute timeout the listener recorded `events=0 transports=0`, and no `*.live-receive.receipt.preserves` exists.
  - So the rail cannot claim cross-node transport, and the shard would deny with `vm-shard-cross-node-transport-unobserved`.
  - The Aspen live Iroh transport is loopback-only as shipped. A routable bind address is a product networking decision outside these review fixes, so task 3 stays unchecked.
- VM closure, measured with `nix path-info -rS` on the node toplevel `nixos-system-node-a-test`: 591 paths, 1,489,970,952 bytes (about 1.49 GB). With the full binding it was 21,713 paths and about 85.6 GB. The guest binding itself is 9 paths and 307,232,136 bytes.
- `anix build -L .#checks.x86_64-linux.dogfood-local-node`: not built. Its only blocker is `checks.nextest`: 2508 tests ran, 2507 passed and 1 timed out. The timeout is the known `blocks::semantic_store::tests::hegel_chunk_store_determinism_range_resumable_and_no_dangling` (180 s), which is outside this change. The dogfood script itself, including the new `cairn-validate` binding and the stale-source denials, did not run.
- `cairn validate --strict` (local): `valid=true`, no issues.

Tasks 1, 3 and 4 stay unchecked until `dogfood-local-node` and `nixos-vm-multinode` build on a source binding the cohort can produce.
