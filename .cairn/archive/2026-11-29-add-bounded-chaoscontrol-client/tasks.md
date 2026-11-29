## Client boundary

- [x] [serial] Implement versioned finite input, canonical retention and prerequisite-valid prefix reduction. r[molten.chaoscontrol_client.bounded_input]
- [x] [serial] Connect WorkloadExecutor to existing admitted native multi-process Raft operations and independent observations. r[molten.chaoscontrol_client.real_execution]
- [x] [serial] Preserve storage uncertainty, explicit recovery provenance and per-participant fault-off horizons. r[molten.chaoscontrol_client.observation]
- [x] [serial] Add healthy, reached duplicate-application, property-suppressed, no-op, missing-participant, unreached-fault and incomplete controls. r[molten.chaoscontrol_client.controls]
- [x] [serial] Document supported guest dependency handoff and exact unavailable prerequisites. r[molten.chaoscontrol_client.guest_boundary]

## Evidence and closeout

- [x] [serial] Execute focused native tests, retain original-build independent repeat and validate source/lifecycle policy. r[molten.chaoscontrol_client.verification]
- [x] [depends:chaoscontrol-molten-cohort] Produce the compatible measured guest closure and obtain independent campaign/replay qualification through ChaosControl #19: bounded single-vCPU three-guest campaigns, snapshot-backed replay of a retained finding and candidate verdicts, under disposable experimental trust. r[molten.chaoscontrol_client.guest_boundary]

Every task is checked. The guest qualification below is bounded ChaosControl guest-execution evidence; it is not production, release or repeatability evidence.

## Parent native observation (2026-11-13)

The bounded-client selection passed 15 tests. A separate retention-enabled
native run passed all six native tests, including healthy recovery, reached
duplicate application, required-property suppression, fresh-process original
repeat and actual valid-prefix reduction. `evidence/native-2026-11-13/` retains
the resulting canonical inputs, owner observations, fault/horizon markers and
checks. The source-revision environment inputs were unavailable for this local
run; these artifacts do not establish immutable-source or guest qualification.
The missing measured guest, persistent-device/transport cohort and independent
ChaosControl campaign/replay acceptance remain open and are not archived.

## Immutable native evidence reconciliation

The later [2026-11-15 invocation](evidence/native-2026-11-15/invocation.json)
and [result log](evidence/native-2026-11-15/run.log) retain six passing native
tests from the exact Nix-built executable, including the independent
fresh-process original repeat and valid-prefix reduction. They supersede the
earlier missing-source-context statement for that native build only.

The [offline reconciliation](evidence/native-2026-11-15/reconciliation.json)
remeasured the original source NAR and executable and matched their recorded
BLAKE3 identities. Original/repeat build bindings, canonical input and oracle
bytes are identical. This records existing execution plus new identity checks,
not a new test run or qualification of later builds. No retained canonical
execution bytes were changed.

Native process-crash evidence could not satisfy the guest-closure and
independent ChaosControl campaign/replay task. That task was closed only by the
2026-11-29 guest campaigns and replay below.


## Aspen guest prerequisites (2026-11-29)

- [x] [serial] Add the guest-mode node entry `live_process::guest::chaoscontrol_guest_node`: one admitted node per guest, membership/addresses/disposable keys from an explicit cohort input or `molten.guest.*` kernel command line, no shared run directory or same-VM signal files, faults left to the ChaosControl schedule. r[molten.chaoscontrol_client.guest_boundary]
- [x] [serial] Add the versioned guest profile `chaoscontrol-three-guest-raft-v1` (signed closure manifest, ChaosControl kernel binding, source bindings, `guest_dependencies`) with positive and negative tests. r[molten.chaoscontrol_client.guest_boundary]
- [x] [serial] Package the runtime-only guest closure as `.#molten-chaoscontrol-guest` (BLAKE3-measured executable, closure and newc image; per-build disposable ed25519 signature; non-claims) with `checks.chaoscontrol-guest-closure`, and document the contract in `docs/chaoscontrol-guest-node.md`. r[molten.chaoscontrol_client.guest_boundary]

These prerequisites alone did not complete the cohort task above; the ChaosControl #19 campaigns and replay below did.

## Guest campaign and replay qualification (2026-11-29, ChaosControl #19)

ChaosControl #19 is done: change `add-molten-bounded-cohort` is archived on ChaosControl `main` `2fc7bb080911c0c3704cf2db8a517418a993514b` at `.cairn/archive/2026-11-29-add-molten-bounded-cohort/`. Its `evidence/2026-11-29-fault-campaigns-and-replay.md` holds the campaign rows, replay and candidate verdicts cited here. Run ids name the retained ChaosControl campaign directories.

- **Measured closure.** The final campaigns used `/nix/store/3kpmv9768lvq04g4ypwgb1xsiv2rh873-molten-chaoscontrol-guest` ("R2"), built from this branch's `c7648afb3` as a git flake. Its manifest records `source_revision` `c7648afb3b22da4b1a401a36e545e4a9e2c64346`, `source_ref` `blake3:fd6433c1f7436c755f954729035d31feb6a5c987f856e99762a20e1ee3331925`, executable `blake3:f0ee134721ec34ec71237ea6cf640f1f42a06069fffe6897e87b9f877ebcdd65`, image `blake3:e290a84365a02bbba228a173ffb63ef06f4d1bb0bacd8508f28315addb910df6`, closure `blake3:3e28633c7579e6c82488b1827b3bc71135d3cc13451b4c740c5c7be12e52d4c0` (7 paths) and `vcpus_per_guest` 1. Every R2 campaign binds `guest_manifest_ref` `blake3:8fc3a5e714943e94d57abc70797786760b19c6d41419a7e26ecbf57b1cd3b8aa`, the BLAKE3 of that manifest. Each bundle's `sources.json` binds that executable and source ref for guests 0–2.
- **Campaigns (batch `z1`, ChaosControl runner `1a5629b3`, seed 42, 120 s node runs).** All 13 met their `--expect` verdict. Pass: `z1-ctl-n-085624`, `z1-ctl-s-085646` (setup checkpoint restored), `z1-partition-heal-a-085645`, `z1-partition-heal-b-085658`, `z1-process-restart-085740`, `z1-restart-after-apply-085757`, `z1-flush-085836`. Incomplete: `z1-partition-no-heal-085719`, `z1-process-kill-085817`, `z1-crash-no-reboot-085855`. Fail (`rollback` by node-b): `z1-lie-085915` (fsync-lie on R2), and `z1-q-restart-after-apply-a-085935` and `-b-090136` (mutant Q2, `git archive c7648afb3` plus Redb `Durability::None`, manifest `blake3:33e7e627a29d2e5a1874eff9b84e9f007b0340248f99041595a43b7d2d68e5b6`).
- **Replay.** Finding `xm-flush-a-070555`: mutant M (`git archive 6ee37bbf5` without the recovery-export skip) fails with `rollback`. Fresh-process replays after producer exit, `replay-xm-flush-a-2` and `replay-xm-flush-a-3`, are `snapshot_backed_reproduced` (8 observations, scheduler refs equal, setup snapshot `sha256:8dfc3a182f54d4e64c0ad34599843d0a1a23bbc4d072b1be339928537dda5f82`). The first replay, `replay-xm-flush-a`, was `snapshot_backed_not_reproduced`: the TSC repeatability non-claim below. The fsync-lie control `f1-lie-062145` (Aspen `d882c6625`) also replays as `snapshot_backed_reproduced` (`replay-f1-lie`).
- **Candidate verdicts against `xm-flush-a-070555`.** `xm-flush-b-070612` (M) is `still-broken`. `x1-flush-070638` (R `6ee37bbf5`) is `repaired`. The newly bound R2 run `z1-flush-085836` is `repaired`, with equal profile and fault-schedule refs.

### Verification (2026-11-29, close-out)

Run on the ChaosControl campaign host, read-only against the retained run directories:

- R2 remeasured with the `checks.chaoscontrol-guest-closure` steps: the binary, image and closure BLAKE3 refs match the manifest. The manifest signature verifies, and a tampered `vcpus_per_guest` copy is rejected. The newc image holds 1,210 members, including `/molten/bin/molten-guest-node` and `/molten/closure.json`. The entry is listed. An unselected run exits 0, and a launch with absent inputs exits 2. `b3sum manifest.json` is `8fc3a5e7…b3d8aa`, which equals every R2 campaign's `guest_manifest_ref`.
- `anix build -L .#checks.x86_64-linux.chaoscontrol-guest-closure .#molten-chaoscontrol-guest` from this worktree (`c7648afb3`, clean) passed: `/nix/store/bm9wamya1l37wbfjxk538r5g9aqby9z5-molten-chaoscontrol-guest-closure-check`. This path-flake rebuild is a different measured build (`source_revision` `unavailable`, executable `blake3:062a85ff…`), so it exercises the packaging check; it is not the campaign closure.
- ChaosControl's `guest-execution-bundle verify` (release build of runner `1a5629b3`) re-verified the bundles of the 10 z1 runs with a pass or fail verdict, `xm-flush-a-070555`, `xm-flush-b-070612`, `x1-flush-070638`, `f1-lie-062145`, `replay-xm-flush-a-2`, `replay-xm-flush-a-3` and `replay-f1-lie`; all print `verified`. The three incomplete z1 runs have no bundle: intake stops at "consumer oracle requires a complete cohort", as expected. `candidate-verdict` and `replay-verdict` recomputed from the retained directories are byte-identical to the retained `candidate-*.json` and `replay-verdict.json` files.
- `aremote 'cargo test --locked --lib --features chaoscontrol-conformance -- chaoscontrol bounded_read bounded_client live_process::guest'`: 112 passed, 0 failed.

Non-claims:
- Repeatability across boots and replays: the guest reads a host-advancing TSC, and one of three `xm-flush-a` replays did not reproduce.
- The replayed finding comes from mutant M on R `6ee37bbf5`. No R2 failure was replayed; R2 appears in the replay evidence only as a `repaired` candidate.
- Not established: production or operator trust (campaign and manifest keys are disposable experimental keys), release eligibility, physical power-loss durability, SMP determinism, linearizability, or protocol correctness beyond the tested prefix property.
