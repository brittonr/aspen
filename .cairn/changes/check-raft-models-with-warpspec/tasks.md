## Phase 1: Encoding

- [x] [serial] `AspenRaft.tla`: `RQ` and `RR` in the base type table (`MessageTypes`, `PayloadRadix`, `Encodable`, `Encode`, `DecodeRecoveryQuery`, `DecodeRecoveryReport`); `Receive` unchanged. `AspenRaftDiskLoss.tla`: `NextDL` drops and receives through the inbox walk (`InboxLast`, `InboxFull`, `InboxSource`, `InboxSlot`) with `DropMessage(a, b, i)` and `ReceiveDL(c, a, b, keep)`; term-only handlers (`Ignore`, `IgnorePreVoteResponse`) take the code through `TermView` and `Consume`. r[molten.consensus.raft_models_warpspec_cross_check]
- [ ] [serial] TLC 2.19 on the Spark, the model before the encoding against after it, for every disk-loss configuration TLC finishes and `AspenRaft.cfg`: identical distinct states, verdict and trace length, and depth for one-worker runs (table in `docs/raft-tla.md`). r[molten.consensus.raft_models_warpspec_cross_check]

## Phase 2: Fidelity

- [x] [serial] Round refs: a loss or a restart of a rebuilding member marks every query from it and report to it in flight stale (`Staled`, field `mstale`); `HandleRecoveryReport` counts only current-round reports. A ref is compared only for equality and a fresh one differs from every ref in flight, so the stale flag is the exact canonical form; a first version with a per-member round number (`0..MaxInFlight`, least value no in-flight message carries) kept equivalent states apart and gave the log-2 baseline 97,029,854 distinct states against 48,907,344 with the flag. `ASSUME MaxInFlight = 1` (rows rewritten in place). r[molten.consensus.disk_loss_model_report_fidelity]
- [x] [serial] Reports carry `mhasEntries` (`Len(log) > snapIdx`) and `mhasSnapshot` (`snapIdx > 0`); a floor stays empty only while no counted report has either. Witness `AspenRaftDiskLossSnapshotOnlyReport.cfg` (ghost `snapshotOnlyCounted`, tracked only with the new constant `WitnessSnapshotOnly`) must violate `SnapshotOnlyReportNeverCounted`; it joins the campaign. r[molten.consensus.disk_loss_model_report_fidelity]
- [ ] [serial] Rerun every disk-loss configuration with TLC on the final model and record the new counts in `docs/raft-tla.md`. r[molten.consensus.disk_loss_model_report_fidelity]

## Phase 3: warpspec

- [ ] [serial] warpspec CPU driver (pinned `8d28b08210cfbe3cef951aea79bd06a4b34c505b`) on every configuration TLC finishes, base and disk loss, with exact agreement on distinct states and one-worker depth, and the same invariant and trace length for mutants and witnesses. r[molten.consensus.raft_models_warpspec_cross_check]
- [x] [serial] warpspec on `AspenRaftDiskLossFive.cfg`, `AspenRaftDiskLossFourTerms.cfg` (new), `AspenRaftDiskLossFull.cfg` and `AspenRaftPreVoteRejoinFiveFull.cfg`, memory bounded by `--slots`; the five-voter majority-floor mutant violates `ElectionSafety`. r[molten.consensus.raft_models_warpspec_cross_check]

## Phase 4: Campaign and docs

- [ ] [serial] Campaign: TLC only, every run within 40 minutes; the disk-loss baseline at log length 1, the log-2 run as recorded evidence; `node --test verification/tla/raft-campaign.test.mjs`; `anix build -L .#checks.x86_64-linux.production-raft-model`. r[molten.consensus.raft_models_warpspec_cross_check] r[molten.consensus.disk_loss_model_report_fidelity]
- [ ] [parallel] `docs/raft-tla.md`: the encoding over both modules, the equality and agreement tables, the warpspec-only results, the campaign bound's coverage, GPU status and commands. r[molten.consensus.raft_models_warpspec_cross_check]

## Phase 5: Validation

- [ ] [serial] Repository-wide validation, review, sync and archive (parent). r[molten.consensus.raft_models_warpspec_cross_check] r[molten.consensus.disk_loss_model_report_fidelity]

## Verification (2026-12-03, check-raft-models-with-warpspec, partial)

- Encoding equality, TLC 2.19 on the Spark, old (`50ef82c6e` models) against new (step-1 encoding): FreshCohort, NaiveRestart, VoteBeforeCatchUp and PreVoteFreshCohort (one worker) equal on generated, distinct, depth, invariant and trace length; the log-2 baseline (8 workers) equal at 345,395,233 generated, 43,435,073 distinct, depth 92, pass; `AspenRaft.cfg` on the merged tree 13,434,718 / 1,384,693 / depth 39. The pre-vote "after" run and both one-worker five-voter majority-floor runs were still running.
- Final model, TLC = warpspec CPU: campaign baseline (log length 1) 30,613,555 / 4,046,659, depth 74; FreshCohort 4,022, SnapshotOnlyReport 4,597 (13-state trace), NaiveRestart 5,438, VoteBeforeCatchUp 1,514,503 (21), PreVoteFreshCohort 429 (22). warpspec log-2 run 48,907,344 distinct, depth 92. Base configurations re-run by warpspec on the final `AspenRaft.tla` match the spike's TLC counts wherever finished.
- Coverage probes (scratch action properties): admission after a fence is reachable at log length 1; catch-up over a pre-loss commit is not (holds on the whole graph) and is reachable at log length 2.
- `node --test verification/tla/raft-campaign.test.mjs`: 3 passed. `anix build -L .#checks.x86_64-linux.production-raft-model` (aspen1, `AREMOTE_TIMEOUT=12000 ANIX_MAX_JOBS=1 ANIX_CORES=16`): built, exit 0, in 1,966 s for the whole check, so every campaign run fit its 40-minute limit.
- Final Spark CPU results are recorded in `docs/raft-tla.md`: all four larger configurations passed, and the five-voter majority-floor mutant violated `ElectionSafety` in a 26-state trace in both checkers. Final pre-vote baseline counts match exactly; the pre-vote and majority-floor TLC counts also match before and after encoding, prior to the fidelity changes. The larger CPU passes are not TLC results.
