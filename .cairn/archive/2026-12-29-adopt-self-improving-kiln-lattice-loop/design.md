## Context

Kiln's 100x software-factory architecture pairs narrow claim-unit manifests (`.cairn/claim-units.ncl`), Nickel-contracted deterministic benchmarks, and typed Lattice Nickel DAGs (`workflows/*.ncl`) with thin atomic Nushell (`.nu`) leaf scripts. Extending this exact pattern to `brittonr/aspen` (`molten` branch) keeps orchestration uniform across Kiln, Mantle, and Aspen while preserving Aspen's `#![no_std]` pure-kernel boundaries, zero-Python/zero-POSIX discipline, and fail-closed verification culture.

## Decisions

### Decision: Match Kiln's schema_version = 1 claim-unit manifest tailored to Aspen's layout
`.cairn/claim-units.ncl` uses the exact `schema_version = 1` contract (`units`, `generated`, `shared_append`) expected by `kiln-fleet`'s auto-scoper. Generated build plans (`build-plan.json`, `molten-core-no-std-build-plan.json`, `release-policy-build-plan.json`, `crate-hashes.json`, `cairn-policy/generated/*`) are listed under `generated` so mechanical lock/plan refreshes do not cause false claim conflicts across parallel agents.

### Decision: Pin trusted benchmark tools with BLAKE3 and enforce fail-closed Nickel report contracts
`benchmarks/molten-100x/run.nu` computes individual and combined BLAKE3 digests via `b3sum` over `contract.ncl`, `cohort.ncl`, and `run.nu`, checks all 7 pure Molten cores with `cargo check --locked --no-default-features` plus `#![no_std]` attribute and forbidden shell-dependency checks, measures `molten-raft-core` and `molten-raft-runtime` test pass rate and wall time, scans cross-repo `vein` seams when available, and validates the emitted JSON report against `report-contract.ncl` via `nickel eval`.

### Decision: Honest `unavailable_lab_tool` non-claim for `trace-lab`
Following the `inference-lab` contract discipline, `report-contract.ncl` enforces that `trace_lab.status == "unavailable_lab_tool"` MUST pair with `trace_lab.claim_status == "non_claim"` (and `"executed_pass"` MUST pair with `"verified"`). If `trace-lab` is missing on the host, the runner inventories `verification/tla/*.{tla,cfg}` and records an explicit non-claim rather than skipping silently or fabricating a pass.

### Decision: Four composable Lattice DAGs with zero Python or POSIX scripts
All orchestration lives in four typed Lattice `.ncl` DAGs (`molten-100x-verify`, `molten-hillclimb`, `molten-arena`, `molten-factory-loop`) validated with `lattice import` and `lattice authority inspect`:
- `molten-100x-verify.ncl` runs four independent verification arms in parallel after binding candidate commit identity, merging all receipts before the fail-closed verdict gate.
- `molten-hillclimb.ncl` isolates each single-hypothesis edit inside a disposable `onix-worktree-gc` worktree under an optional narrow `kiln_fence`, verifies BLAKE3 trusted-tools hashes before scoring, appends outcomes to `decisions.tsv`, and records `mneme` negative memory on reverts.
- `molten-arena.ncl` uses 12 nodes with three vendor-diverse candidate agents (`claude-opus-5-5-high`, `gemini-4-neon-high`, `gpt-6.2-astra`), hidden operator rubric isolation under `judge-only/`, independent `molten-100x` evaluation, and a separate disposable graft worktree.
- `molten-factory-loop.ncl` pulls `GET /v1/work?repo=brittonr/aspen&actionable_only=true&compact=true`, routes architectural breakthroughs vs narrow Pareto tasks without ambiguous inactive merge edges, emits `kiln.failure-trace.v1` on failures, and enqueues verified winners into Kiln's merge train.

## Risks / Trade-offs

- **Nickel on host `$PATH`**: Some host environments keep `nickel` inside `/nix/store` or the repository flake devShell rather than on default `$PATH`. `benchmarks/molten-100x/run.nu` resolves `nickel` via `$PATH`, then `/nix/store/*nickel*/bin/nickel`, then `nix develop --option builders "" -c nickel` to stay self-contained without mutating the environment.
- **Pinned Cairn validator version drift**: Aspen vendors `cairn-policy/generated/cairn-policy.json` from Cairn revision `965591480848b144bd7e4e7288d3c17675f2ea31` (which includes `generated_agent_workflow_policy`), whereas newer global `cairn` binaries reject that field. Validation must be run with Aspen's pinned `cairn-0.1.0` validator until Aspen's Cairn pin is bumped separately.
- **Cross-repo Vein scan latency**: Scanning `aspen`, `kiln`, and `mantle` indexes ~7,000 files (~20-30s). The benchmark caps `--max-matches` and excludes `target` and `vendor` to keep wall time predictable.
