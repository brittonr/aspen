# Typed Lattice 6-node Pareto hillclimb DAG for Aspen/Molten:
#   Node 0: Baseline Freeze (BLAKE3 trusted-tools hash, disposable onix-worktree-gc
#           worktree, narrow kiln_fence, decisions.tsv & mneme negative memory)
#   Node 1: Agent (`pi`, `workflows/prompts/molten-hillclimb-worker.md`): single grounded hypothesis
#   Node 2: Merge(collect) `trusted_context` + `worker_out`
#   Node 3: Trusted Post-Gate (BLAKE3 hashes, hypothesis, BASE_COMMIT diff,
#           molten-100x benchmarks + #![no_std] purity + Raft tests, strict Pareto compare)
#   Node 4: Keep-or-Revert Enforcer (decisions.tsv, mneme negative memory on revert,
#           narrow kiln_fence release, strict disposable worktree cleanup)
#   Node 5: Condition (`HILLCLIMB_VERDICT=KEPT` vs `HILLCLIMB_VERDICT=REVERTED`)
#
# Validate with:
#   lattice import workflows/molten-hillclimb.ncl
#   lattice authority inspect molten-hillclimb
#
# Run with:
#   lattice run --allow-local-effects molten-hillclimb
let Schema = import "schema.ncl" in
let Workflow = Schema.Workflow in
let make_shell = Schema.make_shell in
let make_agent = fun id prompt_file => Schema.make_agent id prompt_file [] [] [] in
let make_merge = Schema.make_merge in
let make_condition = fun id =>
  Schema.make_condition id [
    { label = "kept", predicate = "contains:HILLCLIMB_VERDICT=KEPT" },
    { label = "reverted", predicate = "contains:HILLCLIMB_VERDICT=REVERTED" },
  ] in
let init_cmd = "nu \"workflows/scripts/molten-hillclimb.nu\" init" in
let post_cmd = "nu --stdin \"workflows/scripts/molten-hillclimb.nu\" post" in
let enforce_cmd = "nu --stdin \"workflows/scripts/molten-hillclimb.nu\" enforce" in
(
  {
    meta = {
      name = "molten-hillclimb",
      description = "Aspen/Molten 6-node Pareto hillclimb loop: freezes BLAKE3 trusted-tools hash and baseline inside a disposable onix-worktree-gc worktree under a narrow kiln_fence, executes one grounded hypothesis consulting decisions.tsv and mneme negative memory, validates BLAKE3 hashes, BASE_COMMIT diff, #![no_std] purity, Raft tests, and strict Pareto delta, logs keep-or-revert to decisions.tsv + mneme, releases fence and cleans worktree, and gates KEPT vs REVERTED.",
      created = "2026-12-09T19:00:00+00:00",
      modified = "2026-12-09T19:00:00+00:00",
    },
    nodes = [
      { id = 0, label = "Baseline Freeze, BLAKE3 Pin, Worktree & Narrow Kiln Fence", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Agent: Single Grounded Pareto Hypothesis Edit", x = 340, y = -120, input_ports = [{ id = 4, label = "prompt", type_tag = "string" }, { id = 5, label = "image", type_tag = "image" }, { id = 6, label = "json", type_tag = "json" }], output_ports = [{ id = 7, label = "text", type_tag = "string" }, { id = 8, label = "json", type_tag = "json" }, { id = 9, label = "image", type_tag = "image" }, { id = 10, label = "artifact", type_tag = "bytes" }, { id = 11, label = "metadata", type_tag = "json" }] },
      { id = 2, label = "Merge Trusted Context & Worker Output", x = 680, y = 0, input_ports = [{ id = 12, label = "trusted_context", type_tag = "any" }, { id = 13, label = "worker_out", type_tag = "any" }], output_ports = [{ id = 14, label = "merged", type_tag = "any" }] },
      { id = 3, label = "Trusted Post-Gate (BLAKE3, #![no_std], Raft & Pareto Delta)", x = 1020, y = 0, input_ports = [{ id = 15, label = "stdin", type_tag = "string" }], output_ports = [{ id = 16, label = "stdout", type_tag = "string" }, { id = 17, label = "stderr", type_tag = "string" }, { id = 18, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Keep-or-Revert Enforcer (decisions.tsv, mneme & Cleanup)", x = 1360, y = 0, input_ports = [{ id = 19, label = "stdin", type_tag = "string" }], output_ports = [{ id = 20, label = "stdout", type_tag = "string" }, { id = 21, label = "stderr", type_tag = "string" }, { id = 22, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Gate Hillclimb Verdict (KEPT vs REVERTED)", x = 1700, y = 0, input_ports = [{ id = 23, label = "value", type_tag = "any" }], output_ports = [{ id = 24, label = "kept", type_tag = "any" }, { id = 25, label = "reverted", type_tag = "any" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 12 },
      { source = 7, target = 13 },
      { source = 14, target = 15 },
      { source = 16, target = 19 },
      { source = 20, target = 23 },
    ],
    configs = [
      make_shell 0 init_cmd 360 false,
      make_agent 1 "prompts/molten-hillclimb-worker.md",
      make_merge 2 ["trusted_context", "worker_out"],
      make_shell 3 post_cmd 600 true,
      make_shell 4 enforce_cmd 120 true,
      make_condition 5,
    ],
    triggers = [],
  }
) | Workflow
