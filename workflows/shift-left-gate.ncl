# Typed Lattice 8-node parallel Shift-Left Gate DAG for Aspen/Molten.
#   Node 0: Preflight & Diff Scope Binding
#   Parallel Arms (fan-out from Node 0):
#     Node 1 (Arm 0): Diff-Scoped Octet Guard (<50ms Tier-0 pure-syn guard: pure-core, no_expect, CNSA 2.0)
#     Node 2 (Arm 1): Diff-Scoped Octet Seams (raw-domain-strings, validators, nickel-drift)
#     Node 3 (Arm 2): Vein Hygiene & Static Scan (.vein.toml excluded archived experiments)
#     Node 4 (Arm 3): Lattice Workflow Export & Schema Validation (all workflows/*.ncl)
#     Node 5 (Arm 4): Pure #![no_std] Core Ratchet Verification (cohort.ncl >= contract floor)
#   Node 6: Merge (collect all 5 parallel arms)
#   Node 7: Fail-Closed Verdict Gate (SHIFT_LEFT_VERDICT=PASS|FAIL)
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
let octet_guard_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" octet-guard" in
let octet_seams_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" octet-seams" in
let vein_drift_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" vein-drift" in
let lattice_lint_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" lattice-lint" in
let nostd_ratchet_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" nostd-ratchet" in
let verdict_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" verdict" in
(
  {
    meta = {
      name = "shift-left-gate",
      description = "Fast parallel Shift-Left assurance DAG for Aspen/Molten: Preflight -> 5 parallel arms (diff-scoped Tier-0 Octet guard, diff-scoped Octet seams, Vein hygiene with .vein.toml, Nickel/Lattice workflow export validation, pure no_std core ratchet) -> Collect Merge -> Fail-Closed SHIFT_LEFT_VERDICT=PASS|FAIL.",
      created = "2026-12-30T23:05:00+00:00",
      modified = "2026-12-31T00:40:00+00:00",
    },
    nodes = [
      { id = 0, label = "Preflight & Diff Scope Binding", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Arm 0: Diff-Scoped Octet Guard (<50ms)", x = 380, y = -360, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Arm 1: Diff-Scoped Octet Seams", x = 380, y = -180, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Arm 2: Vein Hygiene Scan (.vein.toml)", x = 380, y = 0, input_ports = [{ id = 12, label = "stdin", type_tag = "string" }], output_ports = [{ id = 13, label = "stdout", type_tag = "string" }, { id = 14, label = "stderr", type_tag = "string" }, { id = 15, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Arm 3: Lattice Workflow Schema Validation", x = 380, y = 180, input_ports = [{ id = 16, label = "stdin", type_tag = "string" }], output_ports = [{ id = 17, label = "stdout", type_tag = "string" }, { id = 18, label = "stderr", type_tag = "string" }, { id = 19, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Arm 4: Pure no_std Core Ratchet", x = 380, y = 360, input_ports = [{ id = 20, label = "stdin", type_tag = "string" }], output_ports = [{ id = 21, label = "stdout", type_tag = "string" }, { id = 22, label = "stderr", type_tag = "string" }, { id = 23, label = "exit", type_tag = "exitcode" }] },
      { id = 6, label = "Collect 5 Shift-Left Arms", x = 760, y = 0, input_ports = [{ id = 24, label = "arm_octet_guard", type_tag = "string" }, { id = 25, label = "arm_octet_seams", type_tag = "string" }, { id = 26, label = "arm_vein_drift", type_tag = "string" }, { id = 27, label = "arm_lattice_lint", type_tag = "string" }, { id = 28, label = "arm_nostd_ratchet", type_tag = "string" }], output_ports = [{ id = 29, label = "merged", type_tag = "string" }] },
      { id = 7, label = "Fail-Closed Shift-Left Verdict Gate", x = 1140, y = 0, input_ports = [{ id = 30, label = "stdin", type_tag = "string" }], output_ports = [{ id = 31, label = "stdout", type_tag = "string" }, { id = 32, label = "stderr", type_tag = "string" }, { id = 33, label = "exit", type_tag = "exitcode" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 8 },
      { source = 1, target = 12 },
      { source = 1, target = 16 },
      { source = 1, target = 20 },
      { source = 5, target = 24 },
      { source = 9, target = 25 },
      { source = 13, target = 26 },
      { source = 17, target = 27 },
      { source = 21, target = 28 },
      { source = 29, target = 30 },
    ],
    configs = [
      make_shell 0 preflight_cmd 30 true,
      make_shell 1 octet_guard_cmd 30 true,
      make_shell 2 octet_seams_cmd 60 true,
      make_shell 3 vein_drift_cmd 120 true,
      make_shell 4 lattice_lint_cmd 60 true,
      make_shell 5 nostd_ratchet_cmd 60 true,
      make_merge 6 ["arm_octet_guard", "arm_octet_seams", "arm_vein_drift", "arm_lattice_lint", "arm_nostd_ratchet"],
      make_shell 7 verdict_cmd 30 true,
    ],
    triggers = [],
  } | Workflow
)
