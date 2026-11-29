# Tasks

- [x] [serial] Update `src/operator/parts/dogfood/p004/body.rs` so `release-promote` validates canonical Octet and Cairn receipts and denies placeholder strings, with positive and negative unit/CLI tests. r[molten.evidence_gates.release_promote_requires_canonical_receipts]
- [x] [serial] Remove `--claimed-decision` pass minting from `molten test nixos-vm shard-run`, move synthetic shard fixture checks out of `checks.nixos-vm-*`, and add negative tests rejecting unverified synthetic inputs. r[molten.evidence_gates.vm_shard_derived_decision_only]
- [x] [serial] Rename unsigned startup denial VM check in `flake.nix` accurately, wire a real multi-node VM execution check, and update `AGENTS.md` and `docs/distributed-testing.md`. r[molten.evidence_gates.flake_checks_canonical_non_circular]
- [x] [serial] Replace self-copy `deterministic-drift-gate`, disposable `requirement-traceability-gate`, and stdout/`journalctl` `grep` gating in `flake.nix` with canonical receipt verification over real Aspen outputs. r[molten.evidence_gates.flake_checks_canonical_non_circular]
- [x] [serial] Clean up `tests/evidence-matrix.ncl` to eliminate sequential placeholder hashes, remove 10-row aliasing of one `--ignored` test, and align all requirements mapped in `config/capability-report/capabilities.json`. r[molten.testing.evidence_matrix_native_producers]
- [x] [parallel] Implement native execution producers for the locally runnable product capabilities in `config/capability-report/capabilities.json` (durable state recovery, effect uncertainty, cross-process transport, world replay/promotion/restore, control-plane failover) with positive/negative tamper controls. r[molten.testing.evidence_matrix_native_producers]
- [x] [serial] Run focused unit/CLI suites, workspace Octet, Clippy, and strict Cairn validation after all gate repairs. r[molten.evidence_gates.release_promote_requires_canonical_receipts] r[molten.evidence_gates.vm_shard_derived_decision_only] r[molten.evidence_gates.flake_checks_canonical_non_circular] r[molten.testing.evidence_matrix_native_producers]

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
  - The second run failed closed: node_b's ticket advertised only `ip:127.0.0.1:42222`, because the live gossip endpoint bound `127.0.0.1` with relays disabled. The listener recorded `events=0 transports=0`.
  - Fix (approved): `molten node serve --live-iroh --live-bind IP:PORT` and `molten node live-workflow-bundle-apply --send --live-bind IP:PORT`. The option is opt-in; without it the endpoint keeps `127.0.0.1` with relays disabled.
    - Only one explicit unicast address with a fixed port is accepted. `0.0.0.0`, `::`, multicast, port 0 and malformed values are refused (`validate_live_bind_address` in `src/node/daemon/listen/endpoints.rs`).
    - The ticket advertises exactly the bound address, and peer admission is unchanged.
    - Tests (`src/node/daemon/tests/flows/explicitbind.rs`, 4 passed):
      - A real listener/sender pair on `127.0.0.2` carries the send, and the ticket equals the bind.
      - An unadmitted peer is not processed.
      - Wildcard, multicast, port-0 and malformed addresses are refused.
      - The default stays loopback.
  - The rail binds node_b's listener to `192.168.1.2:47000` (`--live-max-events 16`, so gossip neighbor events precede the send) and node_a's sender to `192.168.1.1:47001`.
  - Final run: built (`/nix/store/srwqli94…-vm-test-run-molten-nixos-vm-multinode`).
    - The ticket advertised `ip:192.168.1.2:47000`.
    - node_a's send receipt is `decision "pass"`, from `node:node-a` to `node:node-b`. node_b's live receive receipt is `operation "receive"`, `decision "pass"`, node `node:node-b`.
    - `shard-run` derived `decision "pass"` and `evidence-scope "executable-vm"` with no diagnostics, binding the send and receive refs in `transport`.
    - `aggregate` admitted the shard with `decision "pass"`.
- VM closure (`nix path-info -rS` on the node toplevel `nixos-system-node-a-test`): 591 paths, 1,497,858,248 bytes (about 1.5 GB) on the final build. With the full binding it was 21,713 paths and about 85.6 GB. The guest binding itself is 9 paths and about 307 MB.
- `anix build -L .#checks.x86_64-linux.dogfood-local-node`: not built. Its only blocker is `checks.nextest`: 2508 tests ran, 2507 passed and 1 timed out. The timeout is the known `blocks::semantic_store::tests::hegel_chunk_store_determinism_range_resumable_and_no_dangling` (180 s), which is outside this change. The dogfood script itself, including the new `cairn-validate` binding and the stale-source denials, did not run.
- `cairn validate --strict` (local): `valid=true`, no issues.

After the live-bind change: `aremote 'cargo clippy -p molten --all-targets -- -D warnings'` is clean, and `cargo test -p molten --lib -- explicitbind transfers machine:: pilot:: quality::` passed 79, failed 0. `cargo test -p molten --test cliharness -- dogfood nixos_vm release` passed 7, failed 0. `cargo octet check` reports `Status: clean`.

Task 3 is checked.

## Verification (2026-11-26, task 9 run on merge `b980a8b7b`)

- `aremote 'cargo check -p molten --all-targets'`: 0 errors and 0 warnings.
- Clippy `-D warnings`: clean.
- `cargo test -p molten --lib -- explicitbind transfers machine:: pilot:: quality::`: 79 passed, 0 failed.
- The cliharness filters `dogfood nixos_vm release`: 7 passed, 0 failed.
- Workspace `cargo octet check`: `Status: clean`.
- `cairn validate --strict` (local): valid.
- `anix build -L` for `deterministic-drift-gate`, `requirement-traceability-gate`, `nixos-vm-unsigned-startup-denial` and `nixos-vm-multinode`: all four built.
- `dogfood-local-node` failed in its own script, after `checks.nextest` passed (3743 run, 3743 passed, 41 skipped).
  - The bundle, nix-release, signing and placeholder steps all pass, and both stale-candidate promotions deny as intended.
  - The real promotion denies because the flake's pinned Cairn (`octet-toolchain.inputs.cairn`, `cairn-0.1.0` at `695124d`) emits no `receipt_hash`. The receipt verifier requires that hash (review finding 1), so the strict-run receipt is refused.
  - A Cairn that emits `receipt_hash`, such as the swarm's pinned `cairn 0.2.1`, has to be selected for that step. This is a flake-input decision for the integration owner.
- Tasks 1, 4 and 9 stay unchecked until `dogfood-local-node` builds with that Cairn.

## Verification (2026-11-26, tasks 5–6: evidence matrix and native capability producers)

- Matrix before: 18 rows, every one with a sequential placeholder digest. Twelve were `tests/collaborationnative` rows; ten of those aliased one `--ignored` test across positive and negative rows of five requirements.
- Matrix after: 25 rows, each with one unique command and refs computed from real artifacts:
  - 2 hardening rows: each test asserts that its own row matches the manifest it computes.
  - 1 `cliharness` positive `cli_receipt_first.normative_artifacts` row: the test asserts its input content refs and its canonical `ci-test-run` receipt ref.
  - 22 `molten evidence qualify --scenario <id>` rows: plan ref plus runtime-artifact ref. Each scenario's own test runs it once and must reproduce the checked-in ref, so equality across separate runs is also the determinism check.
- Not claimed, recorded as tracked debt in `docs/proof-workflow.md#evidence-matrix-tracked-debt` and in the `tests/evidence-matrix.ncl` header (no longer only in this file):
  - `native_effect_{installation,authority,completion,lifetime,consumer}`: no canonical artifact without a signed cohort.
  - `cli_receipt_first.negative_fail_closed`: the test emits no receipt by design.
  - `native_effect_uncertainty` rows are marked PARTIAL: they use the producer-owned `EffectRuntime` port, not the native supervisor.
- Unqualified (no producer): `post-effect-uncertainty-same-process`, every `*-nixos-vm` and `*-cross-host` family, and `cross-host-transport`.
- Placeholder refs (including exemption `evidence_ref`) and one command reused across rows now fail closed in three places: the Nickel contract, `build_evidence_matrix_manifest` (`placeholder-ref:` / `aliased-command:`) and `tools/capability-report.rs` (`validate_matrix`).
- Producers live in `src/capability_qualification/products/`: `durable`, `effect`, `transport`, `world`, `control_plane`, plus `peer`, which runs distinct-process peers via the hidden `molten evidence qualify-peer`.
- Every (requirement, family, polarity) in the producer families has exactly one scenario. A passing receipt must be identical to the admitted binary's re-execution.
- Tamper controls cover: flipped checks, relabelled scenarios, swapped plans, environment promotion, unobserved scenarios, an effect with no started child or an untyped failure, a withheld acknowledgement versus no frame, and an untampered durable snapshot control.
- Effect children prove they started by creating a start marker. Native-work uncertainty must have the typed `UncertainExternalOutcome` class.
- `aremote 'cargo nextest run -p molten --profile ci -E "test(/capability_qualification|hardening_core::tests::evidence_matrix|cli_ci_run_receipt|cli_evidence_qualify_peer/)"'` (debug): 48 passed in 136 s. 6 were slow; the world tests ran about 77–81 s each, inside the reviewed `.config/nextest.toml` budget (60 s × 4).
- The same filter under the default profile: 48 passed in 67 s; world tests about 65 s each.
- `aremote 'cargo clippy -p molten --lib --tests --bins -- -D warnings'`: clean.
- `nickel export tests/evidence-matrix.ncl`: ok. Placeholder, repeated-nibble and aliased-command mutants are each rejected.
- `docs/atlas.ncl` regenerated with `scripts/generate-atlas.py --check`: ok.
- Capability-report tool `--self-test`: ok, run through a temporary crate that carries the root `[patch]` sections. Plain `cargo -Zscript tools/capability-report.rs` cannot fetch the ssh-patched `onix-artifact` dependency on leviathan; that problem predates this change.
- `cairn validate --strict`: valid.

## Integration note (2026-11-28, kernel merge): Cairn receipt digest without `cairn-core`

- governance-pins removed the Cargo `cairn-core` dependency (rev `3b4c280b`) that `cairn_receipt_hash_diagnostics` called. Re-adding it at the single pinned Cairn revision `965591480848b144bd7e4e7288d3c17675f2ea31` (0.2.1) resolves `artifact-auth-core` and `artifact-auth-ed25519` from a second `onix-artifact` revision (`e41340be` next to `5f3962d7`), which `validate_resolved_package_identities` denies. The digest is therefore mirrored in `src/operator/dogfood/digest.rs` from Cairn `crates/cairn-core/src/verified/evidence.rs` (`canonical_json` and `canonical_json_hash`, lines 10-41) at that revision. The receipt verifier, its unit-test fixture and the cliharness fixture call `molten::operator_dogfood::digest::canonical_json_hash`.
- Vectors were computed by Cairn itself. A throwaway crate outside the repository, depending on `cairn-core = { git = "https://github.com/OnixResearch/cairn.git", rev = "965591480848b144bd7e4e7288d3c17675f2ea31" }` and `serde_json = "1"`, ran on leviathan as `cargo run -q` in the Aspen dev shell. It printed `cairn_core::canonical_json` and `cairn_core::canonical_json_hash` for seven inputs: nested unsorted objects, arrays of objects, escaped and non-ASCII strings, negative, 64-bit, exponent and float numbers, `{}`, `null`, and byte-order key sorting. It also recomputed the `receipt_hash` of a real `cairn validate --root . --policy policy.json --strict` receipt, produced by the Cairn 0.2.1 CLI over a fresh `cairn init` root: declared and recomputed are both `04d5a883466052fe946472dcf1e6590a91ae0d62c58820ae17c22148e0541249`.
- `cargo tree -e features -i serde_json` in that crate showed only `default` and `std`. Molten builds `serde_json` with `preserve_order` and `raw_value`; neither build enables `arbitrary_precision`, and keys are sorted explicitly, so the output is byte-identical.
- Digests, in input order: `30fd9aae95a1f7275899c7ee032d697c49f6181476d226ea71dec4d54081ed7b`, `38eae92101962dc81b346779dd9c6452dbf277fe19cac39484b7c7d308cd9585`, `dd7c210b7ca67a16d47c2681156fb86c6f9e4bc058dafd082ee4e57ba3f2a73b`, `934e6e8dee055b29575b0866119a6cc2feaf8cc271649bf2929b3f4a2f53175f`, `6e46dd10defc9b56c29a6ec56b508c21f54c08192194e4df25bf36f0c9c3c279`, `03f88b99c3d8073bba8948d6e762aac443b265f606cc05abd4d172f03a4def6a`, `b6490b8688bdf41074903c2e3741554db025bc526289ab9d2b9c75d653f48f12`. The inputs, canonical bytes, digests and the receipt are pinned in `src/operator/dogfood/digest/tests.rs` and `digest/strict-receipt.json`, with a one-byte negative case.

## Verification (2026-11-29, closeout: tasks 1, 4 and 9 on the integration tree)

Tree: the push-2 candidate `960473a1e` plus this closeout's docs, task and tracey-evidence edits. No manifest or lock file changed. The only Rust edits repoint three doc comments at archived change paths, including the `src/operator/dogfood/digest/tests.rs` header that cites this file, after the test runs below.

The only open blocker of tasks 1, 4 and 9 was `checks.dogfood-local-node`, which needed a Cairn that writes `receipt_hash`. That Cairn is now pinned: `dogfood-local-node` runs `octet-toolchain.inputs.cairn`, which follows the single reviewed `cairn-validator` pin, Cairn 0.2.1 at `965591480848b144bd7e4e7288d3c17675f2ea31`, and reads that revision's policy export. The receipt verifier recomputes `receipt_hash` with the local `molten::operator_dogfood::digest::canonical_json_hash`, whose vectors and real strict receipt were computed by Cairn 0.2.1 itself (integration note above).

- **Task 1.** On `980697f02` (KernelMerge2; `960473a1e` differs only in tracey evidence and doc comments), `checks.dogfood-local-node` built. In that check the real promotion passes `molten dogfood verify-decision` with the `cairn-validate` binding and the real Octet gate receipt and object corpus; the placeholder Cairn receipt (`cairn:external-strict-validate-required`) and both stale candidates (`src/main.rs`, `.cairn/specs/evidence-gates/spec.md`) deny under `verify-decision --expect deny`; and the release export verifies with `decision=pass`. The unit and CLI tests are those of the earlier sections and pass again below.
- **Task 4.** `deterministic-drift-gate` and `requirement-traceability-gate` built (earlier sections and KernelMerge2). No `grep` of rendered stdout or `journalctl` gates a check: `nixos-vm-unsigned-startup-denial` checks exit status and receipt files, and `dogfood-local-node` gates every step on `molten dogfood verify-decision` over the canonical receipts. Its one read of stdout extracts the promotion receipt ref, which `molten receipts verify-signed --subject-ref` then verifies against the signed envelope. `nixos-vm-unsigned-startup-denial` and `nixos-vm-multinode` built on `980697f02`.
- **Task 9.** Commands (leviathan through `aremote`):
  - `cargo test -p molten --lib -- …` with the closeout union filter (recorded in `extract-no-std-dataspace-authority-and-protocol-kernels`), which includes `explicitbind transfers machine:: pilot:: quality:: digest capability_qualification hardening_core::`: 1,419 passed, 1 failed, 10 ignored. The failure, `daemon_core::source_binding::tests::verifier_process_executes_the_selected_binary_under_valid_bounds`, is outside this change and passes alone under `cargo test` and `cargo nextest run --profile ci`.
  - `cargo test -p molten --test cliharness -- dogfood nixos_vm release …`: 25 passed, 13 ignored.
  - On `980697f02` (KernelMerge2): workspace Clippy `-D warnings` clean, workspace Octet `Status: clean` with 0 findings, `cargo nextest run --workspace --profile ci` 4,438 of 4,438 passed, strict `cairn validate` valid, and `checks.cairn-validate-strict` built.
- After the four archives (2026-11-29): doc links 320 files, 0 findings; strict `cairn validate` valid before and after each sync and archive (`CAIRN_ARCHIVE_DATE=2026-11-29`); `anix build` of `checks.inherited-tracey-debt` (requirements=3196, covered=730, uncovered=2466, dangling=0), `cairn-validate-strict`, `epoch-archive-dates` and `governance-pins`: all built. This change's four requirements carry compiled `impl` and `verify` markers, so none entered the debt list. The local-startup discrepancy in `docs/technical/operations/node-lifecycle-and-recovery.md` remains (dogfood startup still binds the unqualified fixture gate); its links now point at this archive record.
