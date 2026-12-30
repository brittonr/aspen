# Typed Lattice 7-node parallel Shift-Left Gate DAG for Aspen/Molten.
#   Node 0: Preflight & Diff Scope Binding
#   Parallel Arms (fan-out from Node 0):
#     Node 1 (Arm 0): Diff-Scoped Octet Seams (raw-domain-strings, validators, nickel-drift)
#     Node 2 (Arm 1): Vein Hygiene & Static Scan (.vein.toml excluded archived experiments)
#     Node 3 (Arm 2): Lattice Workflow Export & Schema Validation (all workflows/*.ncl)
#     Node 4 (Arm 3): Pure #![no_std] Core Ratchet Verification (cohort.ncl >= contract floor)
#   Node 5: Merge (collect all 4 parallel arms)
#   Node 6: Fail-Closed Verdict Gate (SHIFT_LEFT_VERDICT=PASS|FAIL)
#
# Validate with:
#   lattice import workflows/shift-left-gate.ncl
#   lattice authority inspect shift-left-gate
#
# Run with:
#   lattice run --allow-local-effects shift-left-gate
let Schema = import "schema.ncl" in
let Workflow = Schema.Workflow in
let make_shell = Schema.make_shell in
let make_merge = Schema.make_merge in
let preflight_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" preflight" in
let octet_seams_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" octet-seams" in
let vein_drift_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" vein-drift" in
let lattice_lint_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" lattice-lint" in
let nostd_ratchet_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" nostd-ratchet" in
let verdict_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" verdict" in
(
  {
    meta = {
      name = "shift-left-gate",
      description = "Fast parallel Shift-Left assurance DAG for Aspen/Molten: Preflight -> 4 parallel arms (diff-scoped Octet seams, Vein hygiene with .vein.toml, Nickel/Lattice workflow export validation, pure no_std core ratchet) -> Collect Merge -> Fail-Closed SHIFT_LEFT_VERDICT=PASS|FAIL.",
      created = "2026-12-30T23:05:00+00:00",
      modified = "2026-12-30T23:05:00+00:00",
    },
    nodes = [
      { id = 0, label = "Preflight & Diff Scope Binding", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Arm 0: Diff-Scoped Octet Seams", x = 380, y = -270, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Arm 1: Vein Hygiene Scan (.vein.toml)", x = 380, y = -90, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Arm 2: Lattice Workflow Schema Validation", x = 380, y = 90, input_ports = [{ id = 12, label = "stdin", type_tag = "string" }], output_ports = [{ id = 13, label = "stdout", type_tag = "string" }, { id = 14, label = "stderr", type_tag = "string" }, { id = 15, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Arm 3: Pure no_std Core Ratchet", x = 380, y = 270, input_ports = [{ id = 16, label = "stdin", type_tag = "string" }], output_ports = [{ id = 17, label = "stdout", type_tag = "string" }, { id = 18, label = "stderr", type_tag = "string" }, { id = 19, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Collect 4 Shift-Left Arms", x = 760, y = 0, input_ports = [{ id = 20, label = "arm_octet_seams", type_tag = "string" }, { id = 21, label = "arm_vein_drift", type_tag = "string" }, { id = 22, label = "arm_lattice_lint", type_tag = "string" }, { id = 23, label = "arm_nostd_ratchet", type_tag = "string" }], output_ports = [{ id = 24, label = "merged", type_tag = "string" }] },
      { id = 6, label = "Fail-Closed Shift-Left Verdict Gate", x = 1140, y = 0, input_ports = [{ id = 25, label = "stdin", type_tag = "string" }], output_ports = [{ id = 26, label = "stdout", type_tag = "string" }, { id = 27, label = "stderr", type_tag = "string" }, { id = 28, label = "exit", type_tag = "exitcode" }] },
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
      make_shell 0 preflight_cmd 30 true,
      make_shell 1 octet_seams_cmd 60 true,
      make_shell 2 vein_drift_cmd 120 true,
      make_shell 3 lattice_lint_cmd 60 true,
      make_shell 4 nostd_ratchet_cmd 60 true,
      make_merge 5 ["arm_octet_seams", "arm_vein_drift", "arm_lattice_lint", "arm_nostd_ratchet"],
      make_shell 6 verdict_cmd 30 true,
    ],
    triggers = [],
  } | Workflow
)
