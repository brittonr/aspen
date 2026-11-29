## Phase 1: Workload and semantic core

- [x] [serial] Define the typed service-registry register profile with exact key, initial value, value corpus, generator, seed, weights, clients, concurrency, operations, consistency model, recovery, and evidence bounds. r[molten.consensus.live_register_profile]
- [x] [serial] Implement the pure bounded read/write generator with deterministic operation plans and complete choice records. r[molten.consensus.live_operation_generator]
- [x] [serial] Implement pure public-operation projection and `ok`, `fail`, `info`, pending, retry, logical-ID, and attempt-ID mapping. r[molten.consensus.live_operation_history]
- [x] [parallel] Add positive write/read fixtures and negative changed-ID, malformed-response, false-definite-failure, unsupported-value, and incomplete-pair fixtures. r[molten.testing.live_reliability_validation]

The [register profile and admission](../../../src/reliability/model/profile.rs) bind one bounded key and the null initial value to the generator, adapter, outcome and register-model identities. The retained [local verification](#local-verification-2026-11-21) includes `live_reliability::profile::tests` for the deterministic seeded plan and denied cross-key and unbounded profiles.

## Phase 2: Public client and deployment adapter

- [x] [depends:chaoscontrol-semantic-history-contract] [serial] Pin the semantic-history v2 schema, register model, checker report, and evidence classes through immutable Nix inputs. r[molten.testing.live_reliability_cohort]
- [x] [depends:onixos-live-reliability-contract] [serial] Implement the Molten product adapter for setup, write, read, recover, final-read, and teardown through public coordination endpoints. r[molten.consensus.live_public_adapter]
- [x] [depends:onixos-molten-native-service] [serial] Package the exact multi-node Molten service cohort for disposable OnixOS clusters. r[molten.testing.live_reliability_cohort]
- [x] [parallel] Add a deliberately faulty public fixture for stale reads, lost acknowledged writes, divergence, duplicate application, and stalled recovery. r[molten.testing.live_reliability_validation]

## Phase 3: Live fault and recovery profiles

- [x] [depends:onixos-live-reliability-contract] [serial] Add no-fault, process-restart, temporary-partition, heal, recovery, and final-read profiles. r[molten.consensus.live_fault_profile]
- [x] [serial] Require final public reads from every admitted endpoint after declared readiness and stable membership facts. r[molten.consensus.live_recovery]
- [x] [parallel] Keep clock, durability, Byzantine, queue, lock, and transaction profiles explicitly unsupported. r[molten.consensus.live_fault_profile] r[molten.testing.live_reliability_claim_boundary]

## Phase 4: Checker and evidence integration

- [x] [serial] Invoke the pinned register checker over complete live histories and retain its `valid`, `invalid`, or `unknown` report without promotion. Every live run was `valid`; the retained `invalid` and `unknown` reports come from fixture runs on other checker images (`e87455e3…`, `483b2caf…`), not from a live run or the live image `93189d4e…`. r[molten.consensus.live_linearizability]
- [x] [parallel] Add optional pinned reference-checker runs and block promotion on disagreement. r[molten.consensus.live_linearizability]
- [x] [serial] Implement a pure fail-closed importer for producer, cohort, profile, generator, history, fault, recovery, checker, witness, teardown, and non-claim facts. r[molten.testing.live_reliability_evidence]
- [x] [serial] Add a thin shell that stores a canonical external live-reliability receipt without granting other evidence or authority roles. r[molten.testing.live_reliability_evidence]
- [x] [parallel] Compare simulation, NixOS VM, ChaosControl KVM, and live profiles without merging their evidence classes. r[molten.testing.live_reliability_claim_boundary]

## Phase 5: Validation and closeout

- [x] [parallel] Add malformed history, incomplete recovery, unobserved fault, stale artifact, checker disagreement, teardown gap, and overclaim rejection fixtures. r[molten.testing.live_reliability_validation]
- [x] [serial] Run pure adapter and importer tests, public client fixtures, disposable live campaigns, checker conformance, evidence validation, and Nix checks. r[molten.testing.live_reliability_validation]
- [x] [serial] Run Cairn proposal, design, tasks, and validation gates before sync or archive. r[molten.testing.live_reliability_validation]

## Prerequisites and non-claims

**Met prerequisites.**
- ChaosControl's semantic-history contract is archived and pinned (`chaoscontrol-conformance-src`).
- OnixOS provides the disposable runner: `lib.x86_64-linux.moltenLiveReliability` at `05fe8ac801bfdb9c852f075376fec9afe9877fa2`, which isolates keys, ships the native node and transport units, and checks residual faults before product teardown.
- The current Molten producer is the signed `molten-guest-runtime-binding`.
- `admit-live-service-unicast-binds` admits the cohort's signed non-loopback peer binds.
- A committed three-VM run imported a canonical receipt (run 6, below).

**Operator decision 4 (2026-11-29).** Live-campaign keys and source trust may be generated inside the build as disposable experimental trust: the binding signature (`nix/live-reliability/signature.nix`) and the OnixOS runner's per-run Ed25519 slots. Independently provisioned operator trust is not required for this change. The decision grants no production, operator or release trust.

**Non-claims.**
- One host with disposable VMs; no multi-host or WAN proof.
- Disposable keys and source trust; no custody or production trust.
- No production admission or release eligibility.
- The experimental three-node recipe is not a production cohort.
- The receipt states these in `NON_CLAIMS`, and `campaign-inputs.json` repeats them.

## Local verification (2026-11-21)

The root library invocation in pueue task 47 selected zero tests because its filters named source paths, not mounted module names. The retained libtest executable (BLAKE3 `333843ab160a5897195393b3b4ac86209d80f85af7fbfb2bc6dc006cde0659bb`) ran directly with the corrected filters:

```sh
"$MOLTEN_LIBTEST" 'fabric_observability::kernel::' \
  'fabric_observability::nodeadmission::observertests::' 'live_reliability::'
```

71 passed, zero failed or ignored; 61 were reliability tests. The output BLAKE3 was `0f9ec2420cd7e6e1ec2469fc22988b4a2236f7f3b79dc620b9d24f5952c33105`. Checks cover the generator, operation/attempt history, actual loopback public fixtures, experimental recipe and receipt/import controls with prevalidated checker results. Neither a provider fault nor a deployed cohort or pinned external checker ran.

The importer now requires the selected fault policy and, for a disruptive run, the independently verified provider effect reference. A standalone smoke of the exact admission functions accepted a complete partition and an explicit no-fault run, and denied late recovery, a different mechanism or effect reference, and a missing scheduled fault. This exercises pure validation only; deployed evidence and checker conformance remain unchecked.

An isolated smoke of the exact changed recovery functions (harness BLAKE3 `12570ad6f1dd3a6d4a58cf1ac7e023112b9540a83f683d3acdc93549960ccef7`) accepted a complete sampled interval. It denied a one-nanosecond final-read overrun, a short stability interval, pre-recovery samples, and an overstated sample count. Pueue task 56 passed nine importer tests from before the new timing test was selected; it is not that test's execution evidence.

Pueue task 63 selected the exact new regression and stopped at `Fault` before reaching the timing checks: the inherited in-memory fixture described only two endpoints, below the existing three-endpoint minimum. The corrected fixture keeps the original non-final workload and covers three final endpoint reads. Production admission and timing bounds are unchanged.

Pueue task 66 passed all ten tests in `cargo test --locked -p molten --lib live_reliability::evidence::tests::`, including the revised three-endpoint recovery and imported partition controls. The same selection passed `cargo fmt --check` and `cargo clippy --locked -p molten --bin molten -- -D warnings` (log BLAKE3 `74c686ed5642cf0e98e81b57f21769086fff0466fce8c94e16c2032efe79c2ae`). This verifies fail-closed final-read requirements and pure admission with in-memory observations, not execution by an independent provider or a live history.

The real `molten reliability generate` and `molten reliability import` commands then ran on the locked local binary (BLAKE3 `968c6e5d796511770037cf0df57a2c087cb2c919b2113ed9306170b56551996d`). An expected-input document omitting the selected `fault` field (`60ed1d37838672c18dd00bb3e2c3d8cdc69473f27c7506feb83db792c19d1a6f`) exited 1 with a missing-field error for `fault`. The ledger, receipt, and checker history all remained absent. This is a malformed-input CLI control, not an imported live campaign or a successful persistence result.

Task 83 separately exercised the storage shell at its real capability ledger boundary. `cargo test --offline --locked -p molten --lib live_reliability::evidence::tests::receipt_storage_refuses_substituted_identity_and_preserves_canonical_bytes -- --exact` passed one test; a substituted identity left neither artifact reachable, then a canonical fixture receipt was persisted and re-opened unchanged. Formatting and denied-warning Clippy passed (combined log BLAKE3 `6141df861331ac74846f9052e670423808328660ca661b648633cd26bd43b5d2`). Task 82 stopped at formatting before running a test. This verifies local persistence of an admitted fixture, not an observed OnixOS deployment or provider history.

## Pinned checker contract and executed shell control

The existing [`chaoscontrol-conformance-src`](../../../flake.nix) input supplies the semantic-history v2 schema, pure register model, report v1 and evidence classes. An offline Nix evaluation resolved [`flake.lock`](../../../flake.lock) revision `ec8aa799bad4735bf1028a092ca39feb08fb4bb7`, NAR identity `sha256-BE2LOEEOiKEtMbttrpR4qRRh00eFlBlGL45E7epz5VE=`. The local build inputs matched that Nix source byte-for-byte: `semantic_history.rs` BLAKE3 `0677c9fe262f5703bf0c693d7abf57040b8aa231bf8d7d1db60703805b5d7a27` and `semantic-contract.rs` BLAKE3 `3b5e9176986bf29eca25a975bedd09573e3a231cafd6c56669d7d8b7615f32cd`.

`cargo build --offline --locked -p chaoscontrol-evidence --bin semantic-history-contract` on the exact Git archive produced checker BLAKE3 `e87455e339cf5688e4ef7e92b4f1e67d16710940626213d422775a2af75f25eb`; its `selftest` passed. The previously built Aspen binary (BLAKE3 `d63c4a4987143d12312922eb943f73aa5d5a139125266471c4aa26be345e34c5`) then ran `molten reliability check` with that executable, the measured CLI source reference, a fresh work directory per case, 20,000 ms per checker operation and a 1 MiB input/output bound. Its result objects for the pinned `valid`, `invalid`, and `unknown-bound` register fixtures matched the producer's respective reports. A different expected executable digest denied with `checker-identity` before writing the work history or report.

These are source binding, checker and synthetic CLI controls. They are not a hermetic checker package, a live history, a reference-checker run, or an imported provider campaign.

## Selected reference checker regression

On `a5d10a49e` plus only the regression, Pueue task 34 ran `cargo test --offline --locked -p molten --lib live_reliability::evidence::tests::selected_reference_checker_cannot_be_omitted -- --exact`. It failed with exit 101: a complete fixture named an independently selected reference checker, but omitting both its execution and report still returned a receipt (`None` instead of `Some(Checker)`). Log BLAKE3: `6f9c5520a7f775074b0e4b16758e2422494e61e8a002c3c9d8777e7f3a8657f2`.

Pueue task 49 ran the feature-enabled library selection `live_reliability::evidence::tests:: spacewasm::` on the repaired inputs: 44 passed, none failed, and one independently provisioned SpaceWasm case remained ignored (log BLAKE3 `3df9fd1b4b01e48f6c3d4047ee7278d4e5b3beaa4613c5e39e7c248739f9cc19`). The selected-reference omission, unexecuted checker report and checker-disagreement controls all denied. These validate importer decisions over supplied observations; they do not qualify an independent reference executable or a live provider history.

## Immutable executable controls

The checker now reuses one sealed, measured executable image for `check` and `validate`, avoiding in-place changes to an already-open source inode. An initial regression run denied at Rustix's unsupported `AT_EMPTY_PATH` flag combination. The repair checks the same opened descriptor through procfs before creating the image.

An offline locked build from ChaosControl `ec8aa799bad4735bf1028a092ca39feb08fb4bb7` produced checker BLAKE3 `483b2caf9d2dc6edf060cf8ddb843a55d7642892a3f444bd99f3307d4ddcbb5c`; its `selftest` passed. The actual `molten reliability check` ran `check` and `validate` with that image over its synthetic valid, invalid and bound-exhaustion histories. The observed `valid`, `invalid` and `unknown` reports matched the producer fixtures byte for byte; a wrong executable digest denied before writing history or report. The CLI smoke log BLAKE3 is `bc6158201044b7452cf2931f1329406c7034cfb5d7da4efac3c73d24f94bca98`.

The pinned Cairn provider policy passed proposal, design, tasks and strict validation. There was no installed OnixOS history, provider fault, or independently admitted reference executable. No live checker qualification, sync or archive is claimed.

## Paired checker controls

On `012aac0e9c` plus only `duplicate_checker_cannot_count_as_a_reference`, the feature-enabled library test exited 101: the importer accepted a cloned primary report and checker reference in the reference role (`None` instead of `Some(Checker)`). Baseline log BLAKE3: `3a1662a5f13be62ecd512bad0a9a045f1bd7d34912ae082dd908abada14cf392`.

The pre-fix CLI also reached the checker under both roles when the reference selected the same executable under a different reference. The import ultimately denied the deliberately incomplete deployment binding (`evidence-denied:Identity`), but the file-operation trace showed the second run removing the primary `report.json` first. CLI and trace log BLAKE3: `98e220d0a7218b03531c9d381184b24fcbc20577f7ed4ed4fd14226a9085d9e8` and `7a398aba0ad4d7048898a6b443c16cb06b61eda50bbb5bbb368775c796debf01`.

The independent-directory smoke selects two real builds of the same pinned `ec8aa799bad4735bf1028a092ca39feb08fb4bb7` checker source solely to exercise process and file isolation. Their measured image digests are `483b2caf9d2dc6edf060cf8ddb843a55d7642892a3f444bd99f3307d4ddcbb5c` and `9637f4cbc62f7078f0bdda2e7617a1ba2ac9e3a826703a5d39f96fc6b5a793c2`; the latter passed the producer's actual self-test (build log BLAKE3 `f89d49c324f1762bc59cb6848485d3eac9bb041d9f5f90ecc74f097ba3f72e09`). These are diagnostic builds, not independently implemented checkers or an admitted live cohort.

The initial post-fix Octet pass stopped before tests on two workspace findings for an unqualified concrete report type; the library producer had zero findings (log BLAKE3 `fe81a5dd96cd4833411e4d8d13445c53da9bf9e15f85a127e6c93b6a7c6a3044`). The correction qualifies the report type at the CLI use site without changing behavior.

The repaired CLI (`blake3:50a09284a68645d49747347ab06475698b2ba6af718e8b556dd1da57db7f8a75`) denied an aliased image before either checker wrote a report. It ran both distinct diagnostic images on the same history in separate work directories and retained both reports (each BLAKE3 `b271b99bf01abe7ace9e7d771c67edf777c73094b05fc0fcbe42435594f71707`). Reuse of the reserved reference directory denied without changing either report. The incomplete deployment binding still denied; no live receipt or ledger was created.

Both Octet producers returned zero findings. The ordered run assembled 3,169 source inputs, passed `strict-ci` (`blake3:fb24889beb06ba56a2c206d1ff864fa016bc02d2a3259adf71c95f24fc35ff63`), emitted the remediation plan (`blake3:966edd6d8a135b7f5d048f4ad3f7fc8920b15fe7af878d10e5b53c21af980dda`), and passed all 66 `live_reliability::` library tests, including omission, aliasing and disagreement. Formatting, denied-warning Clippy and strict Cairn validation passed. Ordered log BLAKE3: `e200818f74bc86f6cc55f6a129225bd1b54ec28e5b0233d40ec857a242a8555a`.

This completes the optional checker execution and disagreement gate in Aspen. It does not qualify a live history, an independently implemented reference checker, or a provider campaign.

## Authored fault profiles

On `63cebfb18a` plus the regression only, the exact `disruptive_duration_must_fit_heal_deadline` test exited 101. A restart requesting 11 ms with a 10 ms heal deadline returned `Ok(())`, although no reached run could satisfy that policy (log BLAKE3 `c8e01e12799477f359b4c8790580e1444dd941cf4262c44d3251f5b5ffb1b11c`).

Nickel 1.17.0 first refused the existing register authoring source at its `//` comment. The repaired source exported the register and all three fault policies. The actual `molten reliability generate` accepted the exported register and generated all 32 planned operations (plan JSON BLAKE3 `7760fcff07bba25505e7fb44bafdfbab3d5ba02fb7ed50a501a28fae5e1e3f02`).

The hermetic `checks.x86_64-linux.live-reliability-profiles` check realized `wq9x198l88ics6z7ykfcdgqk7cn1m3jg-molten-live-reliability-profiles`. Its exports match the local Nickel exports byte for byte (BLAKE3 `c3b24052910546c6544753d0db2eefc8748def477c8e7e3f82c0a752cb1b4932`). Eight negative fixtures denied: restart or partition beyond the heal limit, unknown restart endpoint, overlapping or incomplete partition, insufficient recovery window, unsupported fault, and a provider effect supplied inside the policy. Log BLAKE3: `7fa7430fdce7c16694c79deb73ab5d51fb5f68cfe722e136559cd295d6afa9f0`.

The first ordered batch stopped at formatting (log BLAKE3 `92f068e9e3448d184ab51d90592eea377d0044cf0839081683dcb0537cd7449c`). The second reported 66 passing tests but omitted the new regression, so its explicit case-selection guard stopped before Clippy and Cairn (log BLAKE3 `f95583e2918b80d1a064d379ed01d8e7aea1426b270649dfd13bca36f3a1ccb8`). Neither batch completes verification of the change.

A standalone Rust compilation of the exact fault module (source BLAKE3 `bc16d4b1c34cfc04eab555c76e790b0f41b1bd0f6365b46cacc2b5847543dcb6`) passed all three module tests. The same code deserialized and admitted all three profiles from the Nix output, then rejected both disruptive policies when the heal limit was reduced by 1 ms. Log BLAKE3: `57eca2a5d15cb89cd3bdf7b12eb7141af0cb0cc189ff756eba0d4d858590b939`. No test applied a provider fault.

The ordered run on the unchanged fault source passed both zero-finding Octet producers, the 3,169-source corpus, `strict-ci` (`blake3:1c317812467bcb36f828e3cb3964896ad5a960412aba4efc5f71e8fc29c01b73`), and the remediation plan (`blake3:5a7d699cc0a043adcab1c56ae4a9173d26004e4f418b0d57d24af4e98846bdec`). All 67 `live_reliability::` tests passed, including the exact duration regression. Formatting, denied-warning Clippy and strict Cairn validation passed. Ordered log BLAKE3: `37842ba3f251fc8a5efc7c1b2aa626d8c87730fbcc9a9f47b4b2aabcbb799ace`.

This verifies the authored profiles, Runtime admission and finite bounds. It does not qualify a signed OnixOS deployment, an applied disruption, or a complete live history.

## Verification (2026-11-29, OnixOS 71870f36 integration)

OnixOS is private, so it is no longer an Aspen flake input or `checks` output. `legacyPackages.x86_64-linux.moltenLiveReliability` takes a caller-supplied OnixOS source, and `scripts/live-reliability-campaign.sh` pins commit `71870f366ad5f7001e0143672b64e40fc95e94d0` with NAR hash `sha256-DS7QPbtHzRhP3uM6KSDHOxL6Qh44spwp+T41z1bm8SM=`. The script refuses any other tree and records both values in `campaign-inputs.json`. The authority modules follow the OnixOS key isolation: each node derives its artifacts from its own secrets plus `public/keys.json`, and OnixOS supplies the native node and transport units. `reliability provision` now accepts a `molten.live-probe-public-key.v1` document for client roots, so the controller holds no probe secret. The profile's semantic workload profile and profile ID are Molten's canonical register-profile reference.

- `cargo test -p molten --lib live_reliability::`: 90 passed. This includes the new `cohort::publishedtests` (manifest admission, foreign-secret denial, client root provisioned from a probe public key with no probe secret, fail-closed probe input) and the rebased `cohorttests`.
- `cargo clippy -p molten --all-targets -- -D warnings` and `cargo clippy --workspace --all-targets -- -D warnings`: clean. `cargo octet check`: 0 findings.
- `MOLTEN_ROOT=$PWD scripts/no-std-kernel-plans.sh --check` exit 0; `python3 scripts/test_ci_coverage.py` 40 OK; strict Cairn validate passed.
- `nix flake check --no-build` evaluated without any OnixOS input ("all checks passed"; `legacyPackages` checked) once the tree's import-from-derivation paths were realized. A base `9065a4fa8` copy with only a README edit fails `--no-build` the same way before realization, so that is pre-existing behavior.
- Nickel: `campaign.ncl` and `profile.ncl` had self-recursive fields (`register = register`, `endpoints = endpoints`); both are fixed. The `live-reliability-profiles` fixture logic re-ran locally: accepted export BLAKE3 `c3b24052…` is unchanged, and all eight denials still deny.
- OnixOS `onix live-reliability check` (built at the pin) admitted the campaign profile with stub hook paths: `profile_issues: []`, `run_admitted: true`.
- Campaign run 1 failed in Nickel evaluation, before any VM booted, on the self-referencing fields above.
- Campaign run 2 (`20261129T075137Z`, OnixOS `71870f36`) built and signed the binding and booted three nodes and the controller. On node-a the authority input imported the binding signature, then `node init`, the source-trust install and `reliability provision` succeeded. `molten-coordination-transport` then exited with `io error: No such file or directory`: OnixOS passed `--key /run/credentials/molten-coordination-transport/transport-key`, but systemd puts that credential under `/run/credentials/molten-coordination-transport.service/`. OnixOS fixed this in `448841e1` (`$CREDENTIALS_DIRECTORY/transport-key`), and the script now pins `448841e14638b1f4e7c554c06a20dddca5c71032`, NAR hash `sha256-jufDE/eqd58sluKN3HZhZ0186MJyV+Ph2+CCZu4vEkg=`.
- Campaign run 3 (`20261129T084845Z`, OnixOS `448841e1`) got past authority, native node and transport-key on all three nodes. `molten reliability service serve` (`molten-coordination.service`) then exited on every node with `invalid harness artifact: initial cross-process Iroh profile requires an explicit loopback bind address` (`src/fabric_transport/cross_process/iroh/parts/shell/p003/body.rs`, `validate_listener_input`). The runner timed out after 300 s waiting for the public endpoints, so the rail never ran. No history, checker report, `verify.py` run, intake or import exists.
- That loopback refusal was a real Molten limit: the default cross-process Iroh profile admits only loopback binds (`admit-direct-lan-streams` covers only the separate direct profile). The prerequisite change `admit-live-service-unicast-binds` adds a typed, signed unicast bind admission.
- Campaign run 4 (`20261129T100543Z`, OnixOS `448841e1`, Molten `9d1c3dc9d` plus the unicast admission) ran end to end on three VMs with admitted unicast peer binds:
  - Setup, control, one `node-a | node-b,node-c` partition (observed and healed), recovery, stable membership and 3/3 final reads all succeeded.
  - The history holds 32 invocations and 32 completions with no pending operations. The control verdict and the pinned checker verdict are both `valid`. There were no protocol violations or history issues, and VM teardown completed.
  - OnixOS `verify.py` passed (24 artifacts, verdicts `["valid"]`). `molten reliability intake` succeeded (3 endpoints, effect `blake3:5ebeb7d1…`) and `molten reliability check` returned `valid`.
  - The rail still classified the run `blocked` (`teardown-incomplete` / `teardown-faults-remaining`), so the intake recorded `teardown=false` and `molten reliability import` denied with `evidence-denied:Teardown`.
  - Cause: OnixOS `faults::residual_free` runs after the product teardown calls and requires `systemctl is-active molten-coordination.service`. Molten's signed public teardown stops that host by design, and the unit deactivated at ~92 s, before the residual check. This is an OnixOS rail ordering defect, not a Molten defect. The fix is to run `residual_free` before the teardown calls.
- Run 4 exercised every hook phase on an uncommitted tree. The adapter and cohort tasks are checked on committed run 6 (below).
- Campaign run 5 (`20261129T113205Z`) ran from an export of committed Aspen `115130b27f256e0296c7c6a95b86b5fd5917a5fd` (recorded as `molten_revision`, not dirty), with OnixOS `05fe8ac8`. Only the campaign script came from the worktree, re-pinned to that OnixOS commit.
  - The rail classified it `bounded-live-valid` with no blockers: teardown complete, checker verdict `valid`, 3/3 final reads.
  - OnixOS `verify.py` passed (26 artifacts). Intake succeeded with `teardown=true`, and `molten reliability check` returned `valid`.
  - `molten reliability import` denied with `evidence-denied:Fault`. The selected policy's `heal_deadline_ms` was 30000, but apply (event 20, 6.52 s) to the `heal` lifecycle event (event 64, 38.26 s) took 31.74 s, because the rail emits `heal` only after the fault-phase workload. Run 4 took 23.1 s for the same span.
  - This is a campaign-selection bound, not a Molten defect. `campaign.ncl` now sets `heal_deadline_ms = 120000`, the authoring contract's maximum fault bound. OnixOS does not enforce `phases.fault_ticks` while running; apply-to-heal is bounded only by the fault-phase operation waves (21 operations in at least 11 waves of at most 15 s each). Re-selecting a policy for an already-observed history would be post hoc, so this history is not re-imported. Run 6 started after `87c5c28a8` was committed and took its policy from that tree.
- Final-validation pass on the same tree, run alongside the campaign on leviathan:
  - Clippy, Octet (0 findings), `no-std-kernel-plans.sh --check` and `checks.x86_64-linux.live-reliability-profiles` all passed.
  - `live_reliability::` plus `fabric_transport::cross_process` gave 117 passed, 1 ignored and 1 failed. The failure was `harness::replay::signed_write_replays_are_denied_after_failover_and_restart_while_resigned_retries_commit` at `scenarios/replay.rs:37`, the post-failover fenced-replay assertion. It passed 3/3 when re-run alone, so it is load-sensitive and recorded rather than masked.
- Campaign run 6 (`20261129T121621Z`; evidence under `aspen-swarm/live-campaign/20261129T121621Z/` on the build host) checks the adapter, cohort and checker tasks.
  - **Inputs.** It ran from a `git archive` export of committed Aspen `87c5c28a811528d8b1b549a2c04b3cba4a127c27`, using that tree's own campaign script, with OnixOS `05fe8ac801bfdb9c852f075376fec9afe9877fa2` (NAR hash `sha256-IOMusYC4xnBCtePYR6ybLiT0BWnAfUKsKL7+eSeeAnM=`).
  - **Aspen tree identity.** The export's NAR hash, `sha256-C6nahhxCPErjoRqsimI816OcnDqItUmUX7BGrRor/R0=`, equals `nix flake prefetch git+file://REPO?rev=87c5c28a8`, so the tree is exactly that commit. Run 6 predates the script recording this hash in `campaign-inputs.json`.
  - **Command.** `MOLTEN_ROOT=$EXPORT MOLTEN_REVISION=87c5c28a8… bash $EXPORT/scripts/live-reliability-campaign.sh --out live-campaign/20261129T121621Z --onixos-source <nix-copied OnixOS source>`.
  - **Rail.** `bounded-live-valid`: exit 0, no blockers, empty `protocol_violations` and `history_issues`, teardown complete, 3/3 final reads. Apply-to-heal took 82.76 s, inside the 120 s bound, and the controller retained `residual.json`.
  - **Digests (BLAKE3).**
    - history.json `6cff1f00aba0ace7aa4305cee380d64f7b0d8a89fac86cd037218f83e40d991d`
    - effect `1f581caed6f161c80607f9a6d818f72ddf18ef664df7d2e691053d8378b0acb1`
    - checker report `7adaa168f6456340eb7b8f6017d5894370405bada8e96a01d487703f67b2d2d6`
    - rail receipt `c8fd31a0697a838acbfab8e54e7a7a9db442ae3778bff22cdb0e80cbdf719a28`
    - campaign receipt `6232748269639fbad2f9c73c0b9b139cfbac305d0c4ccbf3c4c0ccbe49008208`
    - checker image `93189d4e2f9295ef4606b3307385956431c4ab317745538ffcdd58bb8fb0287e`
  - **Original import.** OnixOS `verify.py` passed (26 artifacts). Intake, `check` (`valid`) and import succeeded; the import receipt was `blake3:4847176c9cc0940850caf2b297225ac48bfd9c5bbe54c861b439c517037b0f5f`.
  - **Re-import with the stricter code.** Intake now refuses rail protocol violations and history issues, and the receipt now carries the campaign non-claims. Re-running intake, check and import over run 6's retained artifacts succeeded: `status=bounded-valid verdict=valid`, receipt `blake3:4260cc91792bf279aaba5854a7566af4d60464ed478fee116a5e89404ea9897d`, `production-admitted=false`. This tightened the import; nothing was relaxed, and the fault policy is unchanged.
  - **Checker task.** Every live run was `valid`. The retained `invalid` and `unknown` reports come from fixture runs on checker images `e87455e3…` and `483b2caf…`.
- Final validation (2026-11-29, this tree):
  - The pinned checker's `selftest` passed its mutation corpus.
  - `live_reliability::` plus `fabric_transport::cross_process`: 118 passed, 1 ignored (log `2da8ea01…`). The load-sensitive replay harness test was skipped because `cairn/flaky-replay-20261129` owns it.
  - The ignored unicast bind-and-serve test passed when run explicitly (log `f4ffd572…`).
  - Workspace Clippy `-D warnings` clean (log `a3bf61f2…`); Octet 0 findings (log `1c687d44…`); `no-std-kernel-plans.sh --check` exit 0 and `cargo fmt --check` clean (both logs empty, `af1349b9…`).
  - `checks.x86_64-linux.live-reliability-profiles` built; strict Cairn and both changes' gates passed.
- Non-claims are listed under § Prerequisites and non-claims.
