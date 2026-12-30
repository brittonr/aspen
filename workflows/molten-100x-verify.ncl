# Typed Lattice 7-node parallel verification DAG for Aspen/Molten 100x assurance:
#   Node 0: Preflight & Candidate Commit Binding (Zero Python/POSIX ratchet)
#   Parallel Arms (fan-out from Node 0):
#     Node 1 (Arm 0): #![no_std] Purity + Clippy + Vein Hygiene
#     Node 2 (Arm 1): molten-raft-core & molten-raft-runtime Consensus + QUIC + Redb Tests
#     Node 3 (Arm 2): benchmarks/molten-100x/run.nu Ratchet
#     Node 4 (Arm 3): trace-lab / Systems-Lab Invariant Check (honest non-claim when absent)
#   Node 5: Merge (collect all 4 parallel verification arms)
#   Node 6: Fail-Closed Verdict Gate (MOLTEN_100X_VERDICT=PASS|FAIL)
#
# Validate with:
#   lattice import workflows/molten-100x-verify.ncl
#   lattice authority inspect molten-100x-verify
#
# Run with:
#   lattice run --allow-local-effects molten-100x-verify
let Schema = import "schema.ncl" in
let Workflow = Schema.Workflow in
let make_shell = Schema.make_shell in
let make_merge = Schema.make_merge in
let preflight_cmd = "nu --stdin \"workflows/scripts/molten-verify-preflight.nu\"" in
let hygiene_cmd = "nu --stdin \"workflows/scripts/molten-verify-hygiene.nu\"" in
let raft_cmd = "nu --stdin \"workflows/scripts/molten-verify-raft.nu\"" in
let benchmarks_cmd = "nu --stdin \"workflows/scripts/molten-verify-benchmarks.nu\"" in
let tracelab_cmd = "nu --stdin \"workflows/scripts/molten-verify-tracelab.nu\"" in
let verdict_cmd = "nu --stdin \"workflows/scripts/molten-verify-verdict.nu\"" in
(
  {
    meta = {
      name = "molten-100x-verify",
      description = "Typed Lattice 7-node parallel verification DAG for Aspen/Molten 100x assurance (zero Python/POSIX): Preflight -> 4 parallel arms (#![no_std]+Clippy+Vein hygiene, molten-raft-core/molten-raft-runtime consensus+QUIC+Redb tests, benchmarks/molten-100x/run.nu ratchet, trace-lab/systems-lab invariant check) -> Collect Merge -> Fail-Closed MOLTEN_100X_VERDICT=PASS|FAIL.",
      created = "2026-12-09T19:00:00+00:00",
      modified = "2026-12-09T19:00:00+00:00",
    },
    nodes = [
      { id = 0, label = "Preflight & Candidate Binding (Nushell)", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Arm 0: #![no_std] Purity + Clippy + Vein Hygiene", x = 380, y = -270, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Arm 1: molten-raft-core & molten-raft-runtime Consensus+QUIC+Redb", x = 380, y = -90, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Arm 2: benchmarks/molten-100x/run.nu Ratchet", x = 380, y = 90, input_ports = [{ id = 12, label = "stdin", type_tag = "string" }], output_ports = [{ id = 13, label = "stdout", type_tag = "string" }, { id = 14, label = "stderr", type_tag = "string" }, { id = 15, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Arm 3: trace-lab / Systems-Lab Invariant Check", x = 380, y = 270, input_ports = [{ id = 16, label = "stdin", type_tag = "string" }], output_ports = [{ id = 17, label = "stdout", type_tag = "string" }, { id = 18, label = "stderr", type_tag = "string" }, { id = 19, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Collect Parallel Verification Arms", x = 780, y = 0, input_ports = [{ id = 20, label = "arm_hygiene", type_tag = "any" }, { id = 21, label = "arm_raft", type_tag = "any" }, { id = 22, label = "arm_benchmarks", type_tag = "any" }, { id = 23, label = "arm_tracelab", type_tag = "any" }], output_ports = [{ id = 24, label = "merged", type_tag = "any" }] },
      { id = 6, label = "Fail-Closed Verdict Gate (MOLTEN_100X_VERDICT=PASS|FAIL)", x = 1160, y = 0, input_ports = [{ id = 25, label = "stdin", type_tag = "string" }], output_ports = [{ id = 26, label = "stdout", type_tag = "string" }, { id = 27, label = "stderr", type_tag = "string" }, { id = 28, label = "exit", type_tag = "exitcode" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 8 },
      { source = 1, target = 12 },
      { source = 1, target = 16 },
      { source = 5, target = 20 },
      { source = 9, target = 21 },
      { source = 13, target = 22 },
      { source = 17, target = 23 },
      { source = 24, target = 25 },
    ],
    configs = [
      make_shell 0 preflight_cmd 120 true,
      make_shell 1 hygiene_cmd 600 true,
      make_shell 2 raft_cmd 600 true,
      make_shell 3 benchmarks_cmd 600 true,
      make_shell 4 tracelab_cmd 300 true,
      make_merge 5 ["arm_hygiene", "arm_raft", "arm_benchmarks", "arm_tracelab"],
      make_shell 6 verdict_cmd 60 true,
    ],
    triggers = [],
  }
) | Workflow
