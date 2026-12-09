Read `HILLCLIMB_RUN_DIR`, `WORKTREE_PATH`, `BASE_COMMIT`, and `DECISIONS_TSV` from the upstream prompt input.

Read `$HILLCLIMB_RUN_DIR/before.json` and the last 10 rows of `$DECISIONS_TSV`.

Goal: execute ONE grounded, verifiable Pareto improvement inside `$WORKTREE_PATH` that strictly improves at least one axis in `before.json` (`raft_tests.total_passed`, `raft_tests.total_wall_ms`, or `vein_seams.cross_repo_seam_count`) with zero regression on `#![no_std]` purity or any other axis.

Protocol:
1. Inspect `$DECISIONS_TSV` and recent `mneme` negative memory first. If the last 2 attempts reverted on the same premise, file, or debt axis, pivot explicitly to a different root mechanism.
2. Formulate ONE hypothesis before editing. Write a single non-empty UTF-8 line (1 to 240 chars, no tabs or newlines) to `$HILLCLIMB_RUN_DIR/hypothesis.txt`.
3. Apply only that single hypothesis inside `$WORKTREE_PATH`.

Hard Rules:
- Edit repository files ONLY inside `$WORKTREE_PATH`. Never modify the operator checkout directly.
- Never modify `benchmarks/molten-100x/`, `workflows/`, `flake.lock`, `$HILLCLIMB_RUN_DIR/trusted-tools.blake3.json`, `$HILLCLIMB_RUN_DIR/run.json`, or `$DECISIONS_TSV`.
- Preserve `#![no_std]` + `alloc` purity across all 7 pure Molten cores (`molten-raft-core`, `molten-core`, `molten-coordination-core`, `molten-job-dag-core`, `molten-dataspace-core`, `molten-capability-authority-core`, `molten-runtime-admission-core`).
- Never introduce bug-class `#[allow(...)]`, `unwrap()`, `expect()`, `panic!()`, `todo!()`, or Python/POSIX scripts.
- Leave `HEAD` at `BASE_COMMIT` (never commit or push).

Before finishing, run `cargo check --locked --no-default-features` on any touched pure core and `cargo test --locked -p molten-raft-core -p molten-raft-runtime` inside `$WORKTREE_PATH`.
