# Typed Lattice 12-node multi-model arena DAG for architectural Aspen/Molten Cairn breakthroughs:
# Target architectural changes:
#   - fence-guest-placement-ownership
#   - upgrade-multiplexed-iroh-mesh-transport
#   - unify-live-fabric-control-and-data-plane
#   - build-fabric-wasm-sdk-and-effect-runtime
#
# Stages (12 nodes: 0..11):
#   Node 0  : Frame Architectural Task, External Rubric, BLAKE3 Trusted-Tools Pin & 3 Isolated Worktrees
#   Nodes 1..3 (parallel candidate agents, `pi`, `workflows/prompts/molten-arena-candidate.md`):
#     1: claude-opus-5-5-high
#     2: gemini-4-neon-high
#     3: gpt-6.2-astra
#   Node 4  : Merge(collect) `trusted_context` + all 3 candidates
#   Node 5  : Trusted Diff Export, Independent Molten-100x Verification, Cross-Vendor Judge & Graft Provisioner
#   Node 6  : Condition (`ARENA_JUDGE_ROUTE=GRAFT` vs `ARENA_JUDGE_ROUTE=SKIP_GRAFT`)
#   Node 7  : Agent (`pi`, `workflows/prompts/molten-arena-graft.md`): graft winning base in disposable worktree
#   Node 8  : Merge(collect) `trusted_context` + `graft_out`
#   Node 9  : Verify Graft, Winner Binding, Clean Promotion & Scoped Cleanup
#   Node 10 : Condition (`ARENA_VERDICT=PASS` vs `ARENA_VERDICT=FAIL`)
#   Node 11 : Fail Terminal on Skipped Graft (`ARENA_VERDICT=FAIL`)
#
# Validate with:
#   lattice import workflows/molten-arena.ncl
#   lattice authority inspect molten-arena
#
# Run with:
#   ARENA_CHANGE=fence-guest-placement-ownership ARENA_RUBRIC_FILE=/path/to/rubric.md lattice run --allow-local-effects molten-arena
let Schema = import "schema.ncl" in
let Workflow = Schema.Workflow in
let make_shell = Schema.make_shell in
let make_agent = Schema.make_agent in
let make_merge = Schema.make_merge in
let make_condition = Schema.make_condition in
let frame_cmd = "nu \"workflows/scripts/molten-arena.nu\" frame" in
let judge_cmd = "nu --stdin \"workflows/scripts/molten-arena.nu\" judge" in
let verify_cmd = "nu --stdin \"workflows/scripts/molten-arena.nu\" verify" in
let skip_fail_cmd = "nu --stdin \"workflows/scripts/molten-arena.nu\" fail" in
(
  {
    meta = {
      name = "molten-arena",
      description = "Aspen/Molten 12-node multi-model arena DAG for architectural Cairn breakthroughs (fence-guest-placement-ownership, upgrade-multiplexed-iroh-mesh-transport, unify-live-fabric-control-and-data-plane, build-fabric-wasm-sdk-and-effect-runtime): frames hidden rubric + BLAKE3 trusted-tools hashes + 3 isolated onix-worktree-gc worktrees, fans out to claude-opus-5-5-high, gemini-4-neon-high, and gpt-6.2-astra, verifies BASE_COMMIT diffs via molten-100x benchmarks and cross-vendor judge, grafts winner in disposable worktree, verifies and promotes winner cleanly.",
      created = "2026-12-09T19:00:00+00:00",
      modified = "2026-12-09T19:00:00+00:00",
    },
    nodes = [
      { id = 0, label = "Frame Architectural Task, External Rubric & 3 Worktrees", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Candidate 1 (claude-opus-5-5-high)", x = 360, y = -180, input_ports = [{ id = 4, label = "prompt", type_tag = "string" }, { id = 5, label = "image", type_tag = "image" }, { id = 6, label = "json", type_tag = "json" }], output_ports = [{ id = 7, label = "text", type_tag = "string" }, { id = 8, label = "json", type_tag = "json" }, { id = 9, label = "image", type_tag = "image" }, { id = 10, label = "artifact", type_tag = "bytes" }, { id = 11, label = "metadata", type_tag = "json" }] },
      { id = 2, label = "Candidate 2 (gemini-4-neon-high)", x = 360, y = 0, input_ports = [{ id = 12, label = "prompt", type_tag = "string" }, { id = 13, label = "image", type_tag = "image" }, { id = 14, label = "json", type_tag = "json" }], output_ports = [{ id = 15, label = "text", type_tag = "string" }, { id = 16, label = "json", type_tag = "json" }, { id = 17, label = "image", type_tag = "image" }, { id = 18, label = "artifact", type_tag = "bytes" }, { id = 19, label = "metadata", type_tag = "json" }] },
      { id = 3, label = "Candidate 3 (gpt-6.2-astra)", x = 360, y = 180, input_ports = [{ id = 20, label = "prompt", type_tag = "string" }, { id = 21, label = "image", type_tag = "image" }, { id = 22, label = "json", type_tag = "json" }], output_ports = [{ id = 23, label = "text", type_tag = "string" }, { id = 24, label = "json", type_tag = "json" }, { id = 25, label = "image", type_tag = "image" }, { id = 26, label = "artifact", type_tag = "bytes" }, { id = 27, label = "metadata", type_tag = "json" }] },
      { id = 4, label = "Collect Trusted Context & 3 Arena Candidates", x = 720, y = 0, input_ports = [{ id = 28, label = "trusted_context", type_tag = "any" }, { id = 29, label = "candidate_1", type_tag = "any" }, { id = 30, label = "candidate_2", type_tag = "any" }, { id = 31, label = "candidate_3", type_tag = "any" }], output_ports = [{ id = 32, label = "merged", type_tag = "any" }] },
      { id = 5, label = "Trusted Export, Molten-100x Tests & Cross-Vendor Judge", x = 1060, y = 0, input_ports = [{ id = 33, label = "stdin", type_tag = "string" }], output_ports = [{ id = 34, label = "stdout", type_tag = "string" }, { id = 35, label = "stderr", type_tag = "string" }, { id = 36, label = "exit", type_tag = "exitcode" }] },
      { id = 6, label = "Route Judge Verdict (GRAFT vs SKIP_GRAFT)", x = 1400, y = 0, input_ports = [{ id = 37, label = "value", type_tag = "any" }], output_ports = [{ id = 38, label = "graft", type_tag = "any" }, { id = 39, label = "skip", type_tag = "any" }] },
      { id = 7, label = "Agent: Graft Winning Base in Disposable Worktree", x = 1740, y = -120, input_ports = [{ id = 40, label = "prompt", type_tag = "string" }, { id = 41, label = "image", type_tag = "image" }, { id = 42, label = "json", type_tag = "json" }], output_ports = [{ id = 43, label = "text", type_tag = "string" }, { id = 44, label = "json", type_tag = "json" }, { id = 45, label = "image", type_tag = "image" }, { id = 46, label = "artifact", type_tag = "bytes" }, { id = 47, label = "metadata", type_tag = "json" }] },
      { id = 8, label = "Collect Trusted Context & Graft Output", x = 2080, y = -60, input_ports = [{ id = 48, label = "trusted_context", type_tag = "any" }, { id = 49, label = "graft_out", type_tag = "any" }], output_ports = [{ id = 50, label = "merged", type_tag = "any" }] },
      { id = 9, label = "Verify Graft, Promote Winner & Clean Up Worktrees", x = 2420, y = -60, input_ports = [{ id = 51, label = "stdin", type_tag = "string" }], output_ports = [{ id = 52, label = "stdout", type_tag = "string" }, { id = 53, label = "stderr", type_tag = "string" }, { id = 54, label = "exit", type_tag = "exitcode" }] },
      { id = 10, label = "Gate Arena Verdict (ARENA_VERDICT=PASS vs FAIL)", x = 2760, y = -60, input_ports = [{ id = 55, label = "value", type_tag = "any" }], output_ports = [{ id = 56, label = "pass", type_tag = "any" }, { id = 57, label = "fail", type_tag = "any" }] },
      { id = 11, label = "Fail Terminal on Skipped Graft (ARENA_VERDICT=FAIL)", x = 1740, y = 180, input_ports = [{ id = 58, label = "stdin", type_tag = "string" }], output_ports = [{ id = 59, label = "stdout", type_tag = "string" }, { id = 60, label = "stderr", type_tag = "string" }, { id = 61, label = "exit", type_tag = "exitcode" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 12 },
      { source = 1, target = 20 },
      { source = 1, target = 28 },
      { source = 7, target = 29 },
      { source = 15, target = 30 },
      { source = 23, target = 31 },
      { source = 32, target = 33 },
      { source = 34, target = 37 },
      { source = 38, target = 40 },
      { source = 38, target = 48 },
      { source = 43, target = 49 },
      { source = 50, target = 51 },
      { source = 52, target = 55 },
      { source = 39, target = 58 },
    ],
    configs = [
      make_shell 0 frame_cmd 360 false,
      make_agent 1 "prompts/molten-arena-candidate.md" ["claude-opus-5-5-high"] ["candidate_id=1"] ["molten-arena-candidate-1"],
      make_agent 2 "prompts/molten-arena-candidate.md" ["gemini-4-neon-high"] ["candidate_id=2"] ["molten-arena-candidate-2"],
      make_agent 3 "prompts/molten-arena-candidate.md" ["gpt-6.2-astra"] ["candidate_id=3"] ["molten-arena-candidate-3"],
      make_merge 4 ["trusted_context", "candidate_1", "candidate_2", "candidate_3"],
      make_shell 5 judge_cmd 900 true,
      make_condition 6 [
        { label = "graft", predicate = "contains:ARENA_JUDGE_ROUTE=GRAFT" },
        { label = "skip", predicate = "contains:ARENA_JUDGE_ROUTE=SKIP_GRAFT" },
      ],
      make_agent 7 "prompts/molten-arena-graft.md" [] ["role=molten-arena-graft"] ["molten-arena-graft"],
      make_merge 8 ["trusted_context", "graft_out"],
      make_shell 9 verify_cmd 600 true,
      make_condition 10 [
        { label = "pass", predicate = "contains:ARENA_VERDICT=PASS" },
        { label = "fail", predicate = "contains:ARENA_VERDICT=FAIL" },
      ],
      make_shell 11 skip_fail_cmd 30 true,
    ],
    triggers = [],
  }
) | Workflow
