Read `ARENA_RUN_DIR`, `GRAFT_WORKTREE`, and `WINNER` from the upstream prompt input.

Read `$ARENA_RUN_DIR/graft.json`, `$ARENA_RUN_DIR/judge-verdict.md` (when present), and `$ARENA_RUN_DIR/task.md`.

Protocol:
1. If `graft.json` has `skip: true` or `winner: "NONE"`, make zero edits and print `GRAFT_SKIPPED=NONE`.
2. Otherwise edit ONLY inside `graft_worktree_path`, where `winner_patch_path` is already pre-applied. Preserve the winning base changes.
3. Apply each numbered item in `## Graft Instructions` using `$ARENA_RUN_DIR/trusted-candidate-N.diff`, skipping any hunk that conflicts with the winner's invariants and noting why.
4. Respect all items under `## Rejected Alternatives / Pitfalls`.

Hard Rules:
- Never modify the operator checkout, candidate worktrees, `benchmarks/molten-100x/`, `workflows/`, `flake.lock`, or trusted metadata files under `$ARENA_RUN_DIR`.
- Preserve `#![no_std]` + `alloc` purity across all 7 pure Molten cores and full `molten-raft-core` / `molten-raft-runtime` test pass rate.
- Zero Python/POSIX scripts; never commit or push.

Before finishing, run `cargo check --locked --no-default-features` on touched pure cores and `cargo test --locked -p molten-raft-core -p molten-raft-runtime` inside `graft_worktree_path`.
