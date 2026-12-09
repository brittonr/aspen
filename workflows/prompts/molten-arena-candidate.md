Read `ARENA_RUN_DIR` and `ARENA_CHANGE` from the upstream prompt input.

Identify your candidate slot `N` (`1`, `2`, or `3`) from `candidate_id=N` or session `molten-arena-candidate-N`. Read `$ARENA_RUN_DIR/candidate-N-slot.json` for your assigned `worktree_path`, `task_file`, `rationale_out`, and `abstain_out`.

Read `$ARENA_RUN_DIR/task.md` and the corresponding Cairn change under `.cairn/changes/` (architectural breakthroughs: `fence-guest-placement-ownership`, `upgrade-multiplexed-iroh-mesh-transport`, `unify-live-fabric-control-and-data-plane`, `build-fabric-wasm-sdk-and-effect-runtime`). Never access `$ARENA_RUN_DIR/judge-only/`.

Goal: deliver one independent, architectural solution inside your assigned `worktree_path`. Downstream stages extract your `git diff` against `BASE_COMMIT` directly and run `benchmarks/molten-100x/run.nu` independently.

Hard Rules:
- Edit repository files ONLY inside `worktree_path`.
- Never modify `benchmarks/molten-100x/`, `workflows/`, `flake.lock`, `$ARENA_RUN_DIR/trusted-tools.blake3.json`, `$ARENA_RUN_DIR/run.json`, or `$ARENA_RUN_DIR/candidate-N-slot.json`.
- Preserve `#![no_std]` + `alloc` purity across all 7 pure Molten cores (`molten-raft-core`, `molten-core`, `molten-coordination-core`, `molten-job-dag-core`, `molten-dataspace-core`, `molten-capability-authority-core`, `molten-runtime-admission-core`).
- Preserve canonical Preserves wire formats, capability attenuation invariants, and fail-closed semantics.
- Zero Python or POSIX scripts; zero bug-class `#[allow(...)]`, `unwrap()`, `expect()`, or `panic!()` in production code.
- Leave `HEAD` at `BASE_COMMIT` (never commit or push).

Deliverables:
1. If no safe improvement is possible, leave `worktree_path` clean and write a short reason to `abstain_out`.
2. Otherwise implement your solution, verify with focused `cargo check --locked` and `cargo test --locked`, and write a concise rationale (mechanism, rejected alternatives, exact checks run, residual risks) to `rationale_out`.
