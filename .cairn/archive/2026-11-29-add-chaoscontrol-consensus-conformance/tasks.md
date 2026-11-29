## Phase 1: Molten semantic projection

- [x] [serial] Define pure Molten chain observations over initial state, committed control-plane transitions, stable application refs, and lossless observer accounting. r[molten.consensus.chaoscontrol_chain_observation]
- [x] [serial] Map client-session outcomes to acknowledged, definitely rejected, or indefinite while preserving one logical operation identity across retries. r[molten.consensus.chaoscontrol_operation_identity]
- [x] [serial] Add tests for deterministic projection, changed order, duplicate apply, rollback, lossless gaps, malformed refs, stale generation, and indefinite outcomes. r[molten.consensus.chaoscontrol_chain_observation] r[molten.consensus.chaoscontrol_operation_identity]

## Phase 2: Producer contract and guest packaging

- [x] [depends:chaoscontrol-smr-chain-contract] [depends:chaoscontrol-protocol-observation-cohorts] Pin the immutable ChaosControl package revision, workload schema, observation envelope and cohort schemas, hash profile, and accepted evidence classes through Nix-owned inputs. r[molten.testing.chaoscontrol_smr_profile]
- [x] [depends:chaoscontrol-smr-chain-contract] [depends:chaoscontrol-protocol-observation-cohorts] Implement a Rust consumer adapter that invokes the admitted Molten consensus and application paths. r[molten.consensus.chaoscontrol_chain_observation]
- [x] [depends:molten-cross-process-consensus-guest] Package a bounded multi-node Molten guest cohort without workspace-relative runtime inputs: the runtime-only measured closure `molten-chaoscontrol-guest` (profile `chaoscontrol-three-guest-raft-v1`, one node per single-vCPU guest, an explicit absolute cohort input), run as a three-guest ChaosControl cohort. r[molten.testing.chaoscontrol_smr_profile]
- [x] [parallel] Add a deliberately faulty local adapter fixture for divergence, duplicate application, rollback, and stalled recovery diagnostics. r[molten.testing.chaoscontrol_smr_validation]

## Phase 3: Fault and recovery campaigns

- [x] [depends:chaoscontrol-smr-chain-contract] Add the no-fault control and bounded loss, reorder, partition, quorum-loss, leader-crash, follower-crash, restart, and snapshot catch-up profiles. r[molten.consensus.chaoscontrol_fault_profile]
- [x] [serial] Require continuous chain equality, apply-once operation identity, monotonic commit, and deterministic recovered state refs. r[molten.consensus.chaoscontrol_safety]
- [x] [serial] Require stable quorum, inactive disruptive faults, admitted lifecycle state, and a named virtual progress horizon before liveness evaluation. r[molten.consensus.chaoscontrol_liveness]
- [x] [parallel] Share canonical operation corpora and invariant identifiers with whole-system simulation without sharing evidence-profile labels. r[molten.testing.chaoscontrol_smr_claim_boundary]

## Phase 4: Evidence import and operator workflow

- [x] [serial] Implement a pure fail-closed importer for producer, schema, Molten artifact, observer completeness, profile, bound, fault, observation, verdict, replay, and non-claim facts. r[molten.testing.chaoscontrol_smr_evidence]
- [x] [serial] Add a thin shell that imports a ChaosControl bundle and emits a canonical Molten external-evidence receipt. r[molten.testing.chaoscontrol_smr_evidence]
- [x] [parallel] Add operator status for cohort identities, campaign bounds, fault outcomes, safety, liveness preconditions, replay class, blockers, and non-claims. r[molten.testing.chaoscontrol_smr_profile]
- [x] [serial] Deny evidence that promotes KVM workload results into authority, security, Byzantine tolerance, production SLO, deployment, or release claims. r[molten.testing.chaoscontrol_smr_claim_boundary]

## Phase 5: Validation

- [x] [serial] Run pure projection and importer tests, positive and negative fixtures, guest packaging, no-fault and fault campaigns, replay, claim-boundary, and offline bundle checks. r[molten.testing.chaoscontrol_smr_validation] Evidence: the [guest-execution import](evidence/2026-11-29-guest-execution-import.md) imports, through Molten's own importer and real CLI, the ten `z1` pass/fail bundles, the `xm`/`x1`/`f1` findings and the three reproduced replays as canonical receipts (for example `z1-flush-085836` → `blake3:1027de8cad9d36d4e23a3d256d616c15a668f8e63364fc20660efd3e27c91f76`). `status` revalidates every receipt, and the Q2 bundle against the R2 closure is denied as `consumer`.
- [x] [serial] Run Cairn validation and proposal, design, and tasks gates before sync or archive. r[molten.testing.chaoscontrol_smr_validation]

## Offline consumer cutover (2026-11-17)

- [x] [serial] Add an explicitly instrumentation-only pure importer with independently supplied operation/state policy, actual producer source/cohort/history/receipt validation, retained original/repeat semantic data and typed denials. This is completed local work beneath Phase 4. Guest-execution bundles import through the separate guest class (see the 2026-11-29 guest-execution import below). r[molten.testing.chaoscontrol_smr_evidence]
- [x] [parallel] Reconcile the inline projection domain and retained Molten provenance without repairing legacy hash-only SDK events. r[molten.consensus.chaoscontrol_chain_observation]
- [x] [serial] Exercise 47 selected ChaosControl tests, three bounded ledger read regressions and the real import/status CLI, including no-ledger-mutation deny paths. These are source/instrumentation controls, not guest, physical-fault or saved-snapshot observations. r[molten.testing.chaoscontrol_smr_validation]
- [x] [serial] Retain the clean workspace/library Octet producers, complete source corpus, passing strict source gate, remediation plan, selected hermetic Nix checks and byte-identical canonical artifacts in the [source/instrumentation checkpoint](evidence/consumer-cutover-20261117/qualification.json). Preserve the rejected directory-only corpus imports; this does not complete the unchecked execution or replay obligations. r[molten.testing.chaoscontrol_smr_validation]

The optional `chaoscontrol-conformance` feature selects `chaoscontrol-smr` at
`ec8aa799bad4735bf1028a092ca39feb08fb4bb7`; the snapshot-descriptor pin is unchanged.
Source data import and retained-policy status did not by themselves complete the
admitted live Raft/application adapter, the measured guest package or the actual
fault/recovery campaigns. The 2026-11-29 guest cohort section below closes those
obligations with bounded, disposable-trust evidence.

## Local fault and safety slice (2026-11-20)

[`profiles.rs`](../../../src/fabric_consistency/chaoscontrol/conformance/profiles.rs)
declares the no-fault control and finite loss, reorder, partition, quorum-loss,
leader/follower crash, restart, and snapshot catch-up campaigns; disk, clock,
and Byzantine requests are typed denials.
[`safety.rs`](../../../src/fabric_consistency/chaoscontrol/conformance/safety.rs)
binds operation identity and application receipts to the producer chain and is
now used by the fail-closed importer.
[`faulttests.rs`](../../../src/fabric_consistency/chaoscontrol/conformance/faulttests.rs)
exercises divergent, duplicate, rollback, and stalled adapters.
[`shared.rs`](../../../src/fabric_consistency/chaoscontrol/conformance/shared.rs)
shares one canonical operation corpus and invariant vocabulary with the
bounded simulation while requiring distinct evidence-profile labels.
[`conformance_adapter.rs`](../../../src/fabric_consistency/raft/live_cluster/conformance_adapter.rs)
drives the real three-replica in-process Raft and application paths and projects
committed quorum observations through `wire`. The focused selection passed 48
conformance tests plus the native adapter test; the [retained records](evidence/2026-11-20-native-consumer-adapter.md)
keep the exact commands and non-claims. Measured guest packaging, external
campaigns, and validation gates remain open.

## Blocker (resolved 2026-11-29)

The SMR workload and protocol-observation contracts are archived in ChaosControl as `2026-08-07-add-smr-chain-workload` and `2026-11-05-add-protocol-observation-cohorts`. The consumer pins `ec8aa799bad4735bf1028a092ca39feb08fb4bb7` and supplies the compatible inline encoder and bounded instrumentation importer.

The remaining blocker was a measured cross-process Molten guest cohort with admitted distinct-guest transport and persistent-device mappings, a complete source/build/runtime closure, and actual committed-apply/independent-oracle observations. It is met. ChaosControl #19 (`add-molten-bounded-cohort`, archived on ChaosControl `main` `2fc7bb080911c0c3704cf2db8a517418a993514b`) supplies kernel TCP between three single-vCPU guests, a reviewed per-VM data device, the `MultiNodeGuestIntake` bundle core and the chain oracle. It ran this branch's measured closure. The dependency `fabric-consistency-service-runtime` is archived as `2026-07-24-fabric-consistency-service-runtime` with every task checked.

## Local conformance verification

The offline feature-enabled library run on base `4b06df45b` plus the local guard changes passed all 68 tests under `fabric_consistency::chaoscontrol::`. The combined run also selected an unrelated reliability checker regression which failed before its repair; the log BLAKE3 is `d388b4d57bebd3880bc8b89c4dd73d0da0eed5e3714f5c71c0dfcbd852b62315`. The pinned Cairn provider policy passed strict validation and the proposal, design and tasks gates. The measured multi-guest closure and no-fault/fault campaign and replay tasks are still open. The earlier one-VM collaboration workload does not discharge these tasks.

The rehomed local Raft read-index diagnostic ran over three distinct loopback listeners. It completed all six steps and emitted a 1,656-byte packed trace (`blake3:3287a360151166e36f25abd92eb68404aa3de01533f03b23b36a84675094eeee`, log BLAKE3 `e830931277024bca3a0fd6dcdc90f98400edd071dc12363d2cdba86ef1fc0884`). This is a local trace control; it neither builds nor executes the required multi-guest cohort.

## Ordered source verification

The source committed as `f89464442e` passed both pinned Octet producers with zero findings. The ordered sequence enumerated 3,168 explicit Rust sources for the object corpus, imported the workspace artifacts, passed the `strict-ci` gate (`blake3:b3070b1a0ea90e569e24a9e0c687f7f9ad8c4d0975cb634a18bf4ce8ed65162e`), and emitted the remediation plan (`blake3:b106767f31c42267fd00267e98cda2d63e3961e9e49fb286321e54056dbec5b2`). The 71 focused tests, exact loopback trace retest, denied-warning Clippy and pinned strict Cairn validation then passed in order (log BLAKE3 `0d25b2654ab5a4b1977a95c99bff3119e9238c8f72ba853ac1a0a20b0141b95a`). The independent SpaceWasm replay case was not run. Source validation and loopback traces do not count as a measured guest package, fault campaign or independent replay.

## Aspen guest export prerequisites (2026-11-29)

- [x] [serial] Export committed applies from a running guest-mode node as `conformance::cohort` observation records (module `conformance::guest` before the 2026-11-29 Octet rename): producer `ProtocolObservation` with inline `ChainObservation` bytes from the launch's first sequence, `ApplyBinding` sidecar, VMM-bound `scheduler_ref`; validated by `validate_guest_observation`. r[molten.consensus.chaoscontrol_chain_observation]
- [x] [serial] Admit distinct-guest transport only through an `EndpointCapability` bound to one explicit unicast IP; the default cross-process profile stays loopback-only. r[molten.testing.chaoscontrol_smr_profile]

The guest packaging task stayed open until ChaosControl ran the measured closure (below). `molten test chaoscontrol import` still admits only bounded instrumentation; guest-execution bundles import through `import-guest` (see the guest-execution import section below).

## Guest cohort campaigns and replay (2026-11-29, ChaosControl #19)

Source: ChaosControl `main` `2fc7bb08`, `.cairn/archive/2026-11-29-add-molten-bounded-cohort/evidence/2026-11-29-fault-campaigns-and-replay.md`. Run ids name retained ChaosControl campaign directories.

- **Guest package (task 11).**
  - Closure: `/nix/store/3kpmv9768lvq04g4ypwgb1xsiv2rh873-molten-chaoscontrol-guest`, built from this branch's `c7648afb3` as a git flake. `source_revision` is `c7648afb3b22da4b1a401a36e545e4a9e2c64346`, executable `blake3:f0ee134721ec34ec71237ea6cf640f1f42a06069fffe6897e87b9f877ebcdd65`, image `blake3:e290a84365a02bbba228a173ffb63ef06f4d1bb0bacd8508f28315addb910df6`, 7 runtime store paths, `vcpus_per_guest` 1. The build refuses source, vendor and toolchain references.
  - Runtime inputs: each guest boots one initrd that concatenates the per-campaign cohort input at the absolute path `/etc/molten-guest/cohort.json`, this image (`/molten/bin/molten-guest-node`, its runtime `/nix/store` closure, `/molten/closure.json`) and ChaosControl's wrapper archive. Each guest's node state is on its own data device.
  - Every R2 campaign binds manifest `blake3:8fc3a5e714943e94d57abc70797786760b19c6d41419a7e26ecbf57b1cd3b8aa`. The Q2 mutant runs bind their own manifest, `blake3:33e7e627a29d2e5a1874eff9b84e9f007b0340248f99041595a43b7d2d68e5b6`. ChaosControl supplies kernel `/nix/store/d1gy1wcxcdh198bnnx2g6bvnwygggibs-chaoscontrol-vmlinux`, wrapper initrd `/nix/store/yl42h116n7cvplxz34r0lgz966fpp5fq-chaoscontrol-initrd-molten-cohort-node` and disk image `/nix/store/89vx4wylknxsxnphb81x9c2ik1954ir0-molten-cohort-disk-image`.
- **No-fault and fault campaigns.** In batch `z1` (seed 42, 120 s node runs), all 13 runs met their expected verdict:
  - No-fault controls pass, with and without the restored setup checkpoint: `z1-ctl-n-085624`, `z1-ctl-s-085646`.
  - Partition: partition-heal passes (`z1-partition-heal-a-085645`, `-b-085658`), and partition-no-heal is `incomplete` (`z1-partition-no-heal-085719`).
  - Follower process crash and restart: `z1-process-restart-085740` and `z1-restart-after-apply-085757` pass, and `z1-process-kill-085817` is `incomplete`.
  - Storage: whole-VM crash/reboot passes (`z1-flush-085836`), and crash without reboot is `incomplete` (`z1-crash-no-reboot-085855`).
  - Negative controls `fail` with `rollback`: fsync-lie on `z1-lie-085915`, and the Redb `Durability::None` mutant Q2 on `z1-q-restart-after-apply-a-085935` and `-b-090136`.
- **Replay.** The mutant-M finding `xm-flush-a-070555` (on `6ee37bbf5`) replays as `snapshot_backed_reproduced` in fresh processes after producer exit (`replay-xm-flush-a-2`, `-3`). So does the fsync-lie control `f1-lie-062145` (`replay-f1-lie`). `candidate-verdict` judges M `xm-flush-b-070612` `still-broken`, and the R2 run `z1-flush-085836` `repaired`.

### Verification (2026-11-29, close-out)

- `aremote 'cargo test --locked --lib --features chaoscontrol-conformance -- chaoscontrol bounded_read bounded_client live_process::guest'`: 112 passed, 0 failed. This covers projection, wire, admission, fault-profile, safety, shared-corpus, faulty-adapter, guest-export and bounded-ledger tests.
- Offline import through the real CLI (`molten test chaoscontrol`, debug build with `chaoscontrol-conformance`) on a scratch copy of `evidence/consumer-cutover-20261117/`:
  - `import` exits 0 with the retained receipt `blake3:b8931c91ca3104014adbfd770c68a12dc1af6af363f27373f8ac9374deb73a36`, and `status` revalidates it with exit 0.
  - Each of these exits 1 without creating a ledger:
    - a guest-execution claim, denied as `claim`;
    - a guest-execution class with the instrumentation claim, denied as `claim`;
    - the actual `z1-flush-085836` guest bundle, denied as `decode`;
    - parent traversal;
    - a symlink;
    - a FIFO;
    - a truncated bundle, denied as `decode`.
- Guest packaging:
  - The R2 closure was remeasured against its manifest. The signature verifies and a tampered copy is rejected. The image has 1,210 members. Unselected and rejected launches exit 0 and 2.
  - `anix build -L .#checks.x86_64-linux.chaoscontrol-guest-closure` from this worktree passed (`/nix/store/bm9wamya1l37wbfjxk538r5g9aqby9z5-molten-chaoscontrol-guest-closure-check`). That path-flake build is a different measured build, not the campaign closure.
- Offline guest bundles: ChaosControl `guest-execution-bundle verify` (runner `1a5629b3`) re-verified the 10 z1 bundles with a pass or fail verdict, and the M, R, fsync-lie and three replay bundles. The recomputed `candidate-verdict` and `replay-verdict` outputs are byte-identical to the retained files.
- Cairn: strict validation passed with the pinned provider policy, and the proposal, design and tasks gates pass for this change.

Non-claims:
- No KVM campaign ran message loss, reorder, quorum loss, leader crash or snapshot catch-up. Those profiles exist only as declared source profiles.
- Partition has no failing negative control. With one proposer, a commit without a majority cannot surface as a chain-oracle `fail` (mutant P); a second proposer would need a workload change.
- Repeatability across boots and replays is not claimed. The guest reads a host-advancing TSC, and one of three `xm-flush-a` replays was `snapshot_backed_not_reproduced`. The replayed finding is mutant M on `6ee37bbf5`, not an R2 failure.
- Not established: production, operator or release trust (all keys are disposable experimental keys), authority, Byzantine tolerance, production SLOs, physical power-loss durability, SMP determinism, or consensus correctness beyond the tested prefix property.

## Guest-execution evidence import (2026-11-29)

- [x] [serial] Add an explicit guest-execution evidence class to the pure importer (`conformance::guestbundle`). It validates producer identity, the `SSHSIG` bundle and trust signatures under the disposable campaign key the policy names and its trust record, a declared-source binding to the expected measured Molten closure, declared and re-measured artifacts, observer completeness, run bounds, the fault-schedule digest and fault outcomes, the recomputed producer history, Molten's own Phase 1 chain rules, the verdict, the replay class under ChaosControl's class rules, and non-claims. It emits a canonical receipt or a typed denial. The recorded imports copied each policy key from the campaign's own trust record, so their receipts show only that each bundle is consistent with itself; the booted guest image is not measured against the closure. r[molten.testing.chaoscontrol_smr_evidence] r[molten.testing.chaoscontrol_smr_claim_boundary]
- [x] [serial] Add `molten test chaoscontrol import-guest` to the thin shell, and let `status` revalidate guest receipts from their retained inputs. r[molten.testing.chaoscontrol_smr_evidence] r[molten.testing.chaoscontrol_smr_boundary]
- [x] [serial] Import the real retained bundles and record their receipts in the [guest-execution import evidence](evidence/2026-11-29-guest-execution-import.md). r[molten.testing.chaoscontrol_smr_validation]

### Verification (2026-11-29, guest-execution import)

- `aremote 'cargo test --locked --lib --features chaoscontrol-conformance -- chaoscontrol bounded_read bounded_client live_process::guest'`: 129 passed, 0 failed. This includes 17 `guestbundle` tests: the real `z1-process-restart-085740` fixture reproduces its CLI receipt, and every negative denies with its typed reason (signature, trust, consumer, observer, profile, verdict, replay, claim, artifact, run, fault).
- `aremote 'cargo test --locked --lib -- chaoscontrol bounded_read bounded_client'` (no feature): 47 passed, 0 failed.
- `cargo clippy --locked -p molten --all-targets -- -D warnings` passed both without and with `--features chaoscontrol-conformance`, and `cargo fmt --all -- --check` passed.
- The `chaoscontrol-conformance` feature now enables the existing optional `sha2` and `data-encoding` dependencies. `Cargo.lock` is unchanged. The unit2nix plans (`build-plan.json`, `release-policy-build-plan.json`, `molten-core-no-std-build-plan.json`, `nix/no-std-kernels/*`) were regenerated: only `inputsHash`, recorded `Cargo.toml` digests and workspace paths changed. unit2nix reports each root plan "up to date", and `scripts/no-std-kernel-plans.sh --check` exits 0.
- Real import on the campaign host: 17 imports and 17 `status` revalidations exited 0. The Q2 bundle against the R2 closure exited 1 as `consumer`, with no ledger.
- Strict Cairn validation is valid with 0 issues, and the proposal, design and tasks gates PASS. The evidence-publication guard is clean over the new evidence and docs.
- [x] [serial] Clear Octet over the code this change added or renamed. The first remediation qualified paths, merged `guestbundle/` and renamed `conformance::guest` to `conformance::cohort` (`membership.rs`/`startup.rs`/`framing.rs`). The second, with no behaviour change, qualified the CLI shell's `guestbundle` import, renamed `ImportGuest` to `ImportArguments` (the `import-guest` subcommand is unchanged), collected the bundle members instead of growing a map in a loop, renamed the test `Forge` to `Forger` and the `cohort` tests that repeated `cohort`, qualified `cohort/tests/recordtests.rs` and the two imports this branch added to `raft/live_process/guest/export.rs`, moved `guestbundle.rs`/`guestbundletests.rs` to `guestbundle/mod.rs`/`guestbundle/tests/mod.rs` and `sshsig.rs` to `guestbundle/format/`, which brings `conformance/` back to its 13 files, and dropped a duplicate of `validate_history`'s trace bound in `safety.rs`. Receipt field names were unchanged, and the fixture still reproduced `blake3:504897e0caed0f9e808292f3ecfba2cd691c073af18a50d5e2fdbae3ded0fdec`; the review fixes below changed the receipt. r[molten.testing.chaoscontrol_smr_validation]

### Verification (2026-11-29, Octet)

`<members>` below is `-p` for every workspace member: `molten` and the 20 `crates/molten-*` packages, as `checks.octet-workspace` passes them.

- Default gate, the CI command: `aremote 'cargo octet check <members> --artifact-dir target/octet-ci-default3'` (default features, `--all-targets` from `cargo_check_args`) reports `Status: clean`, `Findings: 0`.
- Feature-gated: `cargo octet check <members> --artifact-dir … -- --all-targets --features chaoscontrol-conformance` reports `warning-only` with 44 findings on this tree. The same command on a `git archive` of `origin/molten` (`54963e1b7`) reports 84.
- Per file, no file has more findings than on `origin/molten`. Files this change added or renamed have none: `cli/evidence/chaoscontrolguest.rs`, `conformance/guestbundle/**` and `conformance/cohort/**`. The old `conformance/guest/**` had 34.
  - `safety.rs` drops from 10 to 6: the import is gone, and the three map inserts remain, counted for both the library and the test target. `shared.rs` drops from 2 to 0.
  - The `conformance/` file-count finding stays at 13 files. `raft/live_process/guest/export.rs` stays at 7, and the directory stays at 8 files.
  - Unchanged older debt: `live_cluster/conformance_adapter.rs` (11), `faulttests.rs`, `profilestests.rs`, `safetytests.rs` (1 each), `sharedtests.rs` (2), and `raft/live_process/guest/{mod,node,run,tests,workload}.rs` (2, 4, 1, 6, 1).
- `aremote 'cargo test --locked --lib --features chaoscontrol-conformance -- chaoscontrol bounded_read bounded_client live_process::guest'`: 129 passed. `aremote 'cargo test --locked --lib -- chaoscontrol bounded_read bounded_client'`: 47 passed.
- `cargo clippy --locked -p molten --all-targets [--features chaoscontrol-conformance] -- -D warnings` passed both ways, and `cargo fmt --all -- --check` passed.
- No manifest changed. `MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check` exits 0.
- `anix build .#checks.x86_64-linux.chaoscontrol-guest-closure .#checks.x86_64-linux.cairn-validate-strict .#checks.x86_64-linux.inherited-tracey-debt` built all three checks. Local strict `cairn validate` is valid, and the tasks gate reports PASS.

### Review fixes (2026-11-29, ReviewGuestImporter)

- Replay class: the policy and the producer verdict decode ChaosControl's closed snake_case `ReplayClass` set (`2fc7bb08`). An unknown class in the verdict is a `replay` denial, and in the policy a `decode` denial. The class rules of `cohort_replay::compare_replay` hold against the signed replay bundle:
  - `snapshot_backed_reproduced` needs a failing signed replay, no divergence, the signed observation count, and an original outcome equal to the signed one;
  - `no_bug_found` needs the same over a passing replay;
  - `snapshot_backed_not_reproduced` needs a named divergence that agrees with the signed observation count and, for an outcome divergence, an original outcome that differs from the signed one;
  - the snapshot-validation, schedule-only and error classes never describe a cohort replay, so they are denied.
- New tests: the derived replay tests run over the failing re-export shape. They cover reproduced over a failing run (imports) and over a passing one (denied), `no_bug_found` over a pass (imports) and over a fail (denied), four disagreeing reproductions, a bound non-reproduction plus four unbound ones, and unknown or non-cohort classes. `NotReplayed` is now a struct variant `{}`, so an extra key in the policy is a `decode` denial.
- Consumer check: it is now a declared-source binding (`identity::declared_sources`). The receipt's `closure` records `binding: "declared-sources"` and no longer records the closure `image_ref`. The `Consumer` doc and the docs now say the booted image is not measured. The receipt non-claims add `booted-guest-image-measurement` and `independent-campaign-key-provenance`.
- The key wording in the spec delta, design, this file and `model.rs` now says that the policy names the key, and that the recorded imports copied it from each bundle's own trust record.
- The fixture receipt changed to `blake3:19ea2baf805b942aea497b3a2d29cda747ee84e9f791a700bc06069ae5c9f765`. The real CLI stored the same receipt for `z1-process-restart-085740`.
- Real import, rerun on the campaign host with the refreshed script: 17 imports and 17 `status` revalidations exit 0, and the receipts in the [evidence](evidence/2026-11-29-guest-execution-import.md) are replaced. The Q2 bundle against the R2 closure exits 1 as `consumer` and creates no ledger. The log now records the negative's closure and declared-source refs (`import.log` BLAKE3 `2e39fe90d07e977c564c1117c7f713773e1b182c06d4f3a525dfa3f83ed2970f`).
- Tests: `aremote 'cargo test --locked --lib --features chaoscontrol-conformance -- chaoscontrol bounded_read bounded_client live_process::guest'` passed 133, including 21 `guestbundle` tests. `aremote 'cargo test --locked --lib -- chaoscontrol bounded_read bounded_client'` passed 47.
- `cargo clippy --locked -p molten --all-targets [--features chaoscontrol-conformance] -- -D warnings` passed both ways, and `cargo fmt --all -- --check` passed.
- Octet with the CI command over all 21 members reports `Status: clean`, `Findings: 0`. The feature-gated run reports 44, the same per-file list as the comparison above, and `guestbundle/**` has no findings.
- No manifest changed. `MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check` exits 0.
- `anix build .#checks.x86_64-linux.chaoscontrol-guest-closure .#checks.x86_64-linux.inherited-tracey-debt` built both checks. The evidence-publication guard is clean over the changed evidence, change files and docs.
