## ADDED Requirements

### Requirement: Runtime spine indexes causal turns and cleanly separates redacted diagnostic from replay-complete capsules
r[molten.runtime_spine.causal_index_and_live_capsule_capture] `molten-dataspace-core` turn records MUST bind actor incarnation identity and optional cross-node `CausalParentRef` into `RuntimeTurnCause` so recorded traces form a deterministic causal index. Nodes MUST support an opt-in fixed-capacity flight recorder (`trace capture`, gated by per-scope `observe:trace-capture` / `observe:trace-capture-replay-complete` grants) producing two distinct, non-interchangeable capsule types: `CapsuleKind::DiagnosticRedacted` (scrubbed/watermarked diagnostic bundle) and `CapsuleKind::ReplayComplete` (binding an exact reconstructible starting Prolly snapshot, complete artifact closure, zero evicted turns, and complete permitted effect bytes). Exact offline replay MUST deny `DiagnosticRedacted` or evicted-watermark capsules fail-closed and MUST execute `ReplayComplete` capsules from an empty state root with network disabled.

#### Scenario: ReplayComplete capsule reproduces byte-identical state from an empty state root with network disabled
- GIVEN an admitted actor with flight recording enabled and zero evicted turns captured under `observe:trace-capture-replay-complete`
- WHEN `trace capture` seals a `CapsuleKind::ReplayComplete` bundle and offline replay executes it against a fresh empty state root with network disabled
- THEN offline replay reproduces byte-identical final state and causal turn graph without accessing live adapters or network sockets.

#### Scenario: Diagnostic-only caller cannot export ReplayComplete, and redacted/evicted capsules fail exact replay closed
- GIVEN a caller holding ONLY diagnostic capture authority (`observe:trace-capture`, lacking `observe:trace-capture-replay-complete`) requesting a `ReplayComplete` export, a `CapsuleKind::DiagnosticRedacted` bundle, a ring buffer that evicted turns before capture, or a grant revoked before capsule seal
- WHEN capture authorization, capsule sealing, or exact offline replay runs
- THEN diagnostic-only authority cannot read or export `ReplayComplete` bytes, grant revocation fences capsule sealing fail-closed, evicted buffers cannot seal as `ReplayComplete`, and exact offline replay refuses `DiagnosticRedacted` or watermarked capsules fail-closed.
