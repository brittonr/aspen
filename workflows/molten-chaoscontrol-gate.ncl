# Typed Lattice 5-node ChaosControl deterministic hypervisor gate DAG for
# Aspen/Molten Raft QUIC over Iroh on OnixOS:
#   Node 0: Preflight & Cross-Repo Contract Binding (ChaosControl profile + OnixOS modules)
#   Parallel Arms (fan-out from Node 0):
#     Node 1 (Arm 0): molten-raft-runtime Iroh QUIC + Redb Fault & Recovery Suite
#     Node 2 (Arm 1): ChaosControl Deterministic Cohort Probe (relay-kill, asymmetric-partition,
#                     leader-kill, snapshot-integrity) emitting kiln.failure-trace.v1 on violation
#   Node 3: Merge (collect both arms)
#   Node 4: Fail-Closed Verdict Gate (MOLTEN_CHAOSCONTROL_GATE_VERDICT=PASS|ARTIFACT_BUILD_REQUIRED|FAIL)
#
# Validate with:
#   nickel typecheck workflows/molten-chaoscontrol-gate.ncl
#   lattice import --check workflows/molten-chaoscontrol-gate.ncl
#   lattice import workflows/molten-chaoscontrol-gate.ncl
#   lattice authority inspect molten-chaoscontrol-gate
let Schema = import "schema.ncl" in
let Workflow = Schema.Workflow in
let make_shell = Schema.make_shell in
let make_merge = Schema.make_merge in
let preflight_cmd = "nu --stdin \"workflows/scripts/molten-chaoscontrol-preflight.nu\"" in
let raft_cmd = "nu --stdin \"workflows/scripts/molten-chaoscontrol-raft.nu\"" in
let cohort_cmd = "nu --stdin \"workflows/scripts/molten-chaoscontrol-cohort.nu\"" in
let verdict_cmd = "nu --stdin \"workflows/scripts/molten-chaoscontrol-verdict.nu\"" in
(
  {
    meta = {
      name = "molten-chaoscontrol-gate",
      description = "Typed Lattice 5-node ChaosControl deterministic hypervisor gate connecting Aspen/Molten Raft QUIC transport (molten-raft-runtime) to ChaosControl's 3-node OnixOS fleet cohort (contracts/onixos-fleet-cohort/profile.ncl), enforcing Iroh relay loss, asymmetric partition, leader kill, and snapshot integrity invariants and emitting kiln.failure-trace.v1 on any violation.",
      created = "2026-12-09T20:15:00+00:00",
      modified = "2026-12-09T20:15:00+00:00",
    },
    nodes = [
      { id = 0, label = "Preflight & OnixOS/ChaosControl Contract Binding", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Arm 0: molten-raft-runtime Iroh QUIC + Redb Fault Suite", x = 380, y = -120, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Arm 1: ChaosControl OnixOS Cohort Fault Probe", x = 380, y = 120, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Collect ChaosControl Gate Arms", x = 760, y = 0, input_ports = [{ id = 12, label = "arm_raft", type_tag = "any" }, { id = 13, label = "arm_cohort", type_tag = "any" }], output_ports = [{ id = 14, label = "merged", type_tag = "any" }] },
      { id = 4, label = "Fail-Closed Verdict & kiln.failure-trace.v1 Emitter", x = 1120, y = 0, input_ports = [{ id = 15, label = "stdin", type_tag = "string" }], output_ports = [{ id = 16, label = "stdout", type_tag = "string" }, { id = 17, label = "stderr", type_tag = "string" }, { id = 18, label = "exit", type_tag = "exitcode" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 8 },
      { source = 5, target = 12 },
      { source = 9, target = 13 },
      { source = 14, target = 15 },
    ],
    configs = [
      make_shell 0 preflight_cmd 120 true,
      make_shell 1 raft_cmd 600 true,
      make_shell 2 cohort_cmd 900 true,
      make_merge 3 ["arm_raft", "arm_cohort"],
      make_shell 4 verdict_cmd 60 true,
    ],
    triggers = [],
  }
) | Workflow
