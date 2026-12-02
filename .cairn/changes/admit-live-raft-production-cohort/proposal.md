## Why

The live replicated Raft engine (`fabric_consistency::raft`, profile `raft` / `live-raft-static-v1`) backs the reliability and collaboration-scope services, but nothing in Aspen can express its production admission. Its start planner hard-codes `production_admitted: false`, recovery forces the same value, and six consumers each re-check a bare boolean. The engine is not in the consensus engine registry, so the registry's production gate cannot even name it. No typed policy, operator approval receipt, or decision exists.

`add-consensus-fast-path-acceleration` and the live reliability work are blocked on an exact production-admitted base cohort. On 2026-11-29 the operator decided (decision 1) to build that admission as a typed, fail-closed policy that stays default-off and production-denied. Nothing may claim production admission until the operator declares an environment and approves it.

## What Changes

- Register `live-raft-static-v1` in the consensus engine registry with the new status `policy-gated-denied-production`, caveated as static-membership-only with loopback distinct-process evidence only.
- Add typed environment-scoped production policies and operator approval receipts to `molten-coordination-core`. The kernel parses both from canonical values, and builds neither. (Approvals superseded by the 2026-12-02 amendment below.)
- Add the pure decision `decide_consensus_engine_production_admission`. It admits one exact policy-gated descriptor for one declared environment only when that environment's policy and a matching operator approval are present and current. Anything missing, mismatched, expired, not yet valid, or unevaluable denies. (Since the 2026-12-02 amendment: the policy alone, on the node's startup source binding; the reserved `production` scope always denies.)
- Author the live Raft registration in Nickel (`config/consensus-production-admission/`) with no declared environment, plus contract fixtures and a Nix check.
- Replace the hard-coded `production_admitted: false` in the start plan and in recovery with values read from the decision receipt. The plan also carries the receipt ref.
- Make the six consumers (reliability launch and recipe validation, collaboration-scope configuration and child, readiness, readiness-evidence import) accept only the exact denial receipt the shell's decision returns.
- **Amendment (2026-12-02, operator decision).** Drop the signed operator approval: the committed environment policy alone admits, with no approval, signature, window or expiry fail-stop. Bind the policy to the runtime its evidence ran on: the policy names `source_binding_ref` (BLAKE3 of the runtime binding's `binding.json`), a node admits only when its own startup source binding equals it, and a node on another binding (an upgraded binary) keeps serving in the bound denial and records why. Evidence bundles refuse summaries from another binding, `reliability verify-policy-evidence` checks a policy's bundles, and `reliability verify-production-policy` replaces `production-approval-encode` and `verify-production-approval`. The startup binding's source excludes `registration.ncl`. Operator procedure: `docs/live-raft-production-admission.md`.

## Impact

- **Files**: `crates/molten-coordination-core/src/roster/{mod.rs,engine/{mod,types,descriptor}.rs,engine/production/{live,warrant}.rs,engine/gate/production.rs,tests/**}`; `crates/molten-raft-core/src/admission.rs`; `src/fabric_consistency/raft/{clearance,mod,service,tests}.rs` and its admission, recovery and test parts; the test plan fixtures under `src/fabric_consistency/raft/`; the control-registry golden digest (`src/raft/control/golden.rs`); the six consumer files under `src/reliability/` and `src/collaborationscope/`; `config/consensus-production-admission/**`; `nix/consensus-production-admission.nix` and `flake.nix`; `docs/distributed-system-fabric.md`, `docs/fabric-port-ownership.md`; `.cairn/specs/consensus/spec.md` through the delta.
- **Testing**:
  - pure-core positive test with a synthetic policy and approval;
  - negative tests for missing, mismatched and expired approvals, wrong engines, partial evidence and malformed values;
  - a bounded Hegel window property;
  - shell tests that plans, recovery and consumers accept only the bound denial;
  - `checks.consensus-production-admission-policy`;
  - Clippy, Octet and strict Cairn validation.
- **Behaviour**: unchanged today. Every path still denies production; plans, services, readiness and evidence additionally name the denial receipt.
- **Non-claims**:
  - no environment is declared;
  - no operator approval exists;
  - loopback distinct-process evidence is not environment evidence;
  - nothing here establishes production readiness.
