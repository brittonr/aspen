## Context

- **Models.** `verification/tla/AspenRaft.tla` is the production Raft design model; `AspenRaftDiskLoss.tla` extends it with empty starts, one disk loss and the rebuild (`recover-single-member-disk-loss`). TLC runs both in the `production-raft-model` flake check, each run within a 40-minute limit (`raft-campaign.mjs`).
- **The spike (`r7/warpspec-network`, merged).** warpspec compiles a spec and its TLC config to bit-packed Rust and runs a breadth-first search on CPU threads or an NVIDIA GPU. It refuses to emit more than 16 MB of Rust; over the set-of-records network `AspenRaft.cfg` needed 52 MB. The spike re-encoded `AspenRaft.tla`'s network as canonical per-pair slots of integer codes, with receipts that walk the receiver's inbox, proved the state space unchanged with one-worker TLC on all 16 base configurations, and showed warpspec agreeing exactly. It left `AspenRaftDiskLoss.tla` on the old network (`\E m \in messages`, `DropMessage(m)`, `Receive(m, keep)`), which no longer parses against the merged base, and left the disk-loss message types `RQ` and `RR` outside the code table.
- **Review items (`recover-single-member-disk-loss`, review of `bee4eb6be`).** Queries and reports carried no round ref, so a report from before a restart could complete the new floor, which Rust (`fence::observe_report`) refuses; and a peer was reported empty when `Len(log) = 0`, with no reachable state showing a snapshot-only peer answering.
- **Hosts.** TLC and warpspec run on the DGX Spark `spark-e442` (aarch64, 20 cores, GB10). The flake check builds on aspen1 through `anix`.

## Decisions

### Decision: One code table in the base module

**Choice:** `AspenRaft.tla`'s `MessageTypes` lists `RQ` and `RR` after the ten base types; `PayloadRadix`, `Encodable`, `Encode` and the decoders `DecodeRecoveryQuery`/`DecodeRecoveryReport` cover them. `AspenRaft.tla`'s own actions never send or receive them; its `Receive` is unchanged, and `AspenRaftDiskLoss.tla`'s `ReceiveDL` dispatches `RQ` and `RR` itself and calls `Receive` for the base types.

**Rationale:** the operator chose the base table over a pluggable one. A code's type digit is `NumTypes`-wide, so the table must be one constant tuple; a pluggable table would need every operator over codes to take the table as a parameter. Two unused types cost the base models nothing: codes stay a bijective image of message sets, so the base state graphs are unchanged (`AspenRaft.cfg` re-confirmed), and warpspec drops the unreachable arms.

### Decision: Disk-loss receipts walk the inbox like the base

**Choice:** `NextDL` drops and receives through `InboxLast`/`InboxFull`/`InboxSource`/`InboxSlot` with the new `DropMessage(a, b, i)` and `ReceiveDL(c, a, b, keep)`; `keep` ranges over `0..Bit(Duplicates)`. Handlers that use a whole message get it decoded (`DecodeRecoveryQuery`, `DecodeRecoveryReport`, `DecodeVoteRequest`); handlers that only observe a term and consume (`Ignore`, `IgnorePreVoteResponse`) take the code, with `TermView` (every code's lowest digit is its term) and `Consume(c, a, b, keep)`. The pre-vote arms carry `PreVote /\` as the base `Receive` does. In the final model `ReceiveDL` orders its tests so that `Receive` appears once (a voter's base message, or a Fenced member's append, snapshot or read probe): with `Receive` in two branches warpspec inlined every base handler twice and the five-voter model came to just over its 16 MB limit; with one it is 10.3 MB. The two orders route every message to the same handler.

**Rationale:** the same receipt set as `\E m \in messages, keep`: each in-flight message to `b` is exactly one nonempty inbox entry, and decoding inverts `Encode`. TLC proves it: before and after, every disk-loss configuration TLC finishes reports the same distinct states, verdict and trace length, and the same depth with one worker.

### Decision: A round ref is a stale flag on queries and reports

**Choice:** `RQ` and `RR` carry `mstale`. Queries are sent current (`mstale = FALSE`), reports echo the query's flag, and `HandleRecoveryReport` counts only a current report, observing a stale one only for its term. `DiskLoss(s)`, and `RestartDL(s)` of a member that is not a voter, mark every `RQ` from `s` and `RR` to `s` in flight stale (`Staled`). The base `Restart` is split into `RestartLocal` and `UNCHANGED messages` so that `RestartDL` can change the network. `AspenRaftDiskLoss.tla` assumes `MaxInFlight = 1`, as every disk-loss configuration has, because `Staled` rewrites codes in place and a row of one slot stays in order.

**Rationale:** Rust's ref is unique per process start and only compared for equality: after a new start no ref in flight can equal the member's, and a stale one never becomes current again. Whether each query or report carries the current ref is therefore all the state that matters, and the flag is its canonical form. A first version kept a per-member round number (the least of `0..MaxInFlight` that nothing in flight carries); it was exact too but kept equivalent states apart, and the log-2 baseline grew to 97,029,854 distinct states against 48,907,344 with the flag (43,435,073 before either fidelity change).

### Decision: A report states entries and snapshot separately

**Choice:** `RR` carries `mhasEntries` (the reporter holds an entry past its snapshot boundary, `Len(log) > snapIdx`) and `mhasSnapshot` (`snapIdx > 0`); a floor stays empty only while every counted report has neither. A ghost `snapshotOnlyCounted`, tracked only with the constant `WitnessSnapshotOnly`, records a counted report with a snapshot and no entry, and the campaign's witness `AspenRaftDiskLossSnapshotOnlyReport.cfg` must violate `SnapshotOnlyReportNeverCounted`.

**Rationale:** the model keeps compacted entries in `log` as `1..snapIdx`, so a Rust snapshot-only peer is a model peer with `Len(log) = snapIdx > 0`; the old `mempty = (Len(log) = 0)` was equivalent but did not show it. Separate fields mirror Rust's `last_log_index != 0 || snapshot.is_some()`, and the witness shows such a peer is reachable and answers a floor member without counting as empty. The ghost is gated so it adds no states to the other configurations.

### Decision: The campaign's disk-loss baseline runs at log length 1

**Choice:** `AspenRaftDiskLoss.cfg`, the campaign baseline, keeps three terms and drops the log length to 1. The earlier bound (three terms, log length 2) becomes `AspenRaftDiskLossFull.cfg`, recorded evidence from TLC on the Spark and warpspec, outside the campaign. `docs/raft-tla.md` states what each bound reaches.

**Rationale:** with the fidelity changes the log-2 baseline has 48.9 million distinct states and 382 million generated, and the slot encoding costs TLC about 1.5 times as much per state as the set of records; the flake check runs on aspen1 with 16 workers, where that cannot be relied on to finish within 40 minutes (leviathan took 19.5 minutes at 64 workers for 322 million generated before either change). The operator preferred keeping three terms, which carry the rebuild's term structure (a vote lost in an earlier term, the fence above the floor, catch-up in a later term), over keeping log length 2; at log length 1 the baseline has 4.0 million distinct states. What log length 1 does not reach is catch-up over an entry committed before the loss, which needs a second index; the full run covers it.

### Decision: TLC stays the campaign's checker; warpspec is a recorded cross-check

**Choice:** the flake check runs TLC only, as before. warpspec (pinned `8d28b08210cfbe3cef951aea79bd06a4b34c505b`) runs by hand on the Spark: its CPU driver on every configuration TLC finishes, compared exactly with TLC, then on configurations past TLC's limit (`AspenRaftDiskLossFive.cfg`, `AspenRaftDiskLossFourTerms.cfg`, `AspenRaftPreVoteRejoinFiveFull.cfg`) and the five-voter majority-floor mutant, with `--slots` bounding memory. `docs/raft-tla.md` records the tables and the commands.

**Rationale:** warpspec is young and needs a CUDA or Rust toolchain build per model; the flake check must stay reproducible from nixpkgs. Exact agreement on every configuration both finish is the evidence that warpspec's verdicts on the larger ones mean what TLC's would.

**Alternatives rejected:** running warpspec in the flake check (no nixpkgs package; a 3 to 15 minute rustc compile per configuration); a GPU run as the evidence (the GB10 kernel compile of these models did not finish, see `docs/raft-tla.md`).

## Risks

- **TLC time.** The slot encoding costs TLC more per state than the set of records, and the fidelity fields add states. Every campaign run must still fit 40 minutes on the flake-check builder; the recorded build is the check.
- **Depth.** TLC's depth with several workers is not the BFS depth, so depth is compared only against one-worker TLC runs.
