## Why

TLC is the campaign's checker for the Raft TLA+ models, and every campaign run must finish within 40 minutes. Several runs the R7 evidence needs do not: the five-voter disk-loss baseline (`AspenRaftDiskLossFive.cfg`) stopped at depth 41 with 16 million states queued, the three-voter disk-loss run at four terms was never tried, and the five-voter rejoin model at the three-voter bounds (`AspenRaftPreVoteRejoinFiveFull.cfg`) had not finished after 25 minutes. warpspec, a TLA+-to-bit-packed-Rust model checker with CPU and GPU drivers, checks such spaces in minutes, but only for specs it can compile within its 16 MB generated-code limit.

The spike `r7/warpspec-network` (merged) re-encoded `AspenRaft.tla`'s network for warpspec and proved the base state space unchanged with TLC. It left the disk-loss model behind: `AspenRaftDiskLoss.tla` still used the set-of-records network, so it no longer parses against the merged base, and its message types `RQ` and `RR` had no codes. The review of the disk-loss model (`recover-single-member-disk-loss`) also left two fidelity items open: reports carried no round ref, so a report from before a restart could complete a new floor, which Rust refuses; and no reachable state showed a peer holding only a snapshot answering a rebuilding member.

## What Changes

- **Encoding:** `RQ` and `RR` join the base type table in `AspenRaft.tla` (code size, encode, decode, range check). `AspenRaftDiskLoss.tla` moves to the inbox walk, `DropMessage(a, b, i)` and `ReceiveDL(c, a, b, keep)`. TLC on the model before and after, for every disk-loss configuration it finishes and for `AspenRaft.cfg`, reports identical counts and verdicts.
- **Fidelity (separate step, new counts):** a round ref per process start of a rebuilding member, carried in queries and echoed in reports, with only current-round reports counted; reports state entries and snapshot separately, empty only with neither; a new campaign witness `AspenRaftDiskLossSnapshotOnlyReport.cfg`.
- **warpspec:** its CPU driver checks every configuration TLC finishes, base and disk loss, with exact agreement; then the five-voter disk-loss baseline, a new four-term three-voter disk-loss configuration `AspenRaftDiskLossFourTerms.cfg`, `AspenRaftPreVoteRejoinFiveFull.cfg` and the five-voter majority-floor mutant.
- **Campaign:** TLC stays the campaign's checker; the snapshot-only witness joins `raft-campaign.mjs`. The disk-loss baseline `AspenRaftDiskLoss.cfg` keeps three terms at log length 1 so that it fits the 40-minute run limit with the slower encoding and the fidelity states; the earlier bound (log length 2) is the new `AspenRaftDiskLossFull.cfg`, recorded TLC and warpspec evidence outside the campaign.
- **Docs:** `docs/raft-tla.md` (the encoding over both modules, the equality and agreement tables, the warpspec-only results, GPU status, commands).

## Impact

- **Files:** `verification/tla/AspenRaft.tla`, `AspenRaftDiskLoss.tla`, every `AspenRaftDiskLoss*.cfg` (the new constant `WitnessSnapshotOnly`), `AspenRaftDiskLossSnapshotOnlyReport.cfg`, `AspenRaftDiskLossFull.cfg` and `AspenRaftDiskLossFourTerms.cfg` (new), `raft-campaign.mjs`, `raft-campaign.test.mjs`; `docs/raft-tla.md`.
- **Testing:** TLC 2.19 old against new on the Spark; warpspec CPU runs on the Spark; `node --test verification/tla/raft-campaign.test.mjs`; `anix build -L .#checks.x86_64-linux.production-raft-model`; strict Cairn validation and the three gates.
- **Behaviour:** no Rust change. The disk-loss model's state counts change with the fidelity step and are recorded as new.
- **Non-claims:**
  - TLC remains the campaign's checker; the flake check does not run warpspec, and no campaign verdict depends on it.
  - warpspec's results past TLC's limit are evidence of a younger checker, cross-validated by exact agreement on every configuration both finish; they are not TLC results.
  - Every bounded-model non-claim of `docs/raft-tla.md` applies to both checkers: finite bounds, a hand-written model, not the Rust code.
  - The GPU driver is not part of the evidence (see `docs/raft-tla.md`).
