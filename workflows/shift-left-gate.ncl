# Typed Lattice 11-node parallel Shift-Left Gate DAG for Aspen/Molten.
#   Node 0: Preflight & Diff Scope Binding
#   Parallel Arms (fan-out from Node 0):
#     Node 1 (Arm 0): Diff-Scoped Octet Guard (<60ms Tier-0 pure-syn guard: pure-core, no_expect, CNSA 2.0)
#     Node 2 (Arm 1): Diff-Scoped Octet Seams (raw-domain-strings, validators, nickel-drift)
#     Node 3 (Arm 2): Vein Hygiene & Static Scan (.vein.toml excluded archived experiments)
#     Node 4 (Arm 3): Lattice Workflow Export & Schema Validation (all workflows/*.ncl)
#     Node 5 (Arm 4): Pure #![no_std] Core Ratchet Verification (cohort.ncl >= contract floor)
#     Node 6 (Arm 5): unit2nix 20-Plan Cargo.lock Hash & Host-Path-Leak Verification (<350ms)
#     Node 7 (Arm 6): Full 23-Crate Pure-Core Tier-0 Octet Guard Ratchet (2,150 files in ~545ms, 0 errors)
#     Node 8 (Arm 7): Full 10-Crate Hexagonal Shell Tier-0 Octet Guard Ratchet (224 files in ~95ms, 0 errors)
#   Node 9: Merge (collect all 8 parallel arms)
#   Node 10: Fail-Closed Verdict Gate (SHIFT_LEFT_VERDICT=PASS|FAIL)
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
let plan_lock_sync_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" plan-lock-sync" in
let pure_core_guard_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" pure-core-guard" in
let shell_guard_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" shell-guard" in
let verdict_cmd = "nu --stdin \"workflows/scripts/shift-left-gate.nu\" verdict" in
(
  {
    meta = {
      name = "shift-left-gate",
      description = "Fast parallel Shift-Left assurance DAG for Aspen/Molten: Preflight -> 8 parallel arms (diff-scoped Tier-0 Octet guard, diff-scoped Octet seams, Vein hygiene with .vein.toml, Nickel/Lattice workflow export validation, pure no_std core ratchet, 20-plan unit2nix Cargo.lock & host-path-leak guard, full 23-crate pure-core guard, full 10-crate hexagonal shell guard) -> Collect Merge -> Fail-Closed SHIFT_LEFT_VERDICT=PASS|FAIL.",
      created = "2026-12-30T23:05:00+00:00",
      modified = "2026-12-31T15:35:00+00:00",
    },
    nodes = [
      { id = 0, label = "Preflight & Diff Scope Binding", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Arm 0: Diff-Scoped Octet Guard (<60ms)", x = 380, y = -630, input_ports = [{ id = 4, label = "stdin", type_tag = "string" }], output_ports = [{ id = 5, label = "stdout", type_tag = "string" }, { id = 6, label = "stderr", type_tag = "string" }, { id = 7, label = "exit", type_tag = "exitcode" }] },
      { id = 2, label = "Arm 1: Diff-Scoped Octet Seams", x = 380, y = -450, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Arm 2: Vein Hygiene Scan (.vein.toml)", x = 380, y = -270, input_ports = [{ id = 12, label = "stdin", type_tag = "string" }], output_ports = [{ id = 13, label = "stdout", type_tag = "string" }, { id = 14, label = "stderr", type_tag = "string" }, { id = 15, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Arm 3: Lattice Workflow Schema Validation", x = 380, y = -90, input_ports = [{ id = 16, label = "stdin", type_tag = "string" }], output_ports = [{ id = 17, label = "stdout", type_tag = "string" }, { id = 18, label = "stderr", type_tag = "string" }, { id = 19, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Arm 4: Pure no_std Core Ratchet", x = 380, y = 90, input_ports = [{ id = 20, label = "stdin", type_tag = "string" }], output_ports = [{ id = 21, label = "stdout", type_tag = "string" }, { id = 22, label = "stderr", type_tag = "string" }, { id = 23, label = "exit", type_tag = "exitcode" }] },
      { id = 6, label = "Arm 5: unit2nix 20-Plan Lock Sync", x = 380, y = 270, input_ports = [{ id = 24, label = "stdin", type_tag = "string" }], output_ports = [{ id = 25, label = "stdout", type_tag = "string" }, { id = 26, label = "stderr", type_tag = "string" }, { id = 27, label = "exit", type_tag = "exitcode" }] },
      { id = 7, label = "Arm 6: Full 23-Crate Pure-Core Guard (~545ms)", x = 380, y = 450, input_ports = [{ id = 28, label = "stdin", type_tag = "string" }], output_ports = [{ id = 29, label = "stdout", type_tag = "string" }, { id = 30, label = "stderr", type_tag = "string" }, { id = 31, label = "exit", type_tag = "exitcode" }] },
      { id = 8, label = "Arm 7: Full 10-Crate Shell Guard (~95ms)", x = 380, y = 630, input_ports = [{ id = 32, label = "stdin", type_tag = "string" }], output_ports = [{ id = 33, label = "stdout", type_tag = "string" }, { id = 34, label = "stderr", type_tag = "string" }, { id = 35, label = "exit", type_tag = "exitcode" }] },
      { id = 9, label = "Collect 8 Shift-Left Arms", x = 760, y = 0, input_ports = [{ id = 36, label = "arm_octet_guard", type_tag = "string" }, { id = 37, label = "arm_octet_seams", type_tag = "string" }, { id = 38, label = "arm_vein_drift", type_tag = "string" }, { id = 39, label = "arm_lattice_lint", type_tag = "string" }, { id = 40, label = "arm_nostd_ratchet", type_tag = "string" }, { id = 41, label = "arm_plan_lock_sync", type_tag = "string" }, { id = 42, label = "arm_pure_core_guard", type_tag = "string" }, { id = 43, label = "arm_shell_guard", type_tag = "string" }], output_ports = [{ id = 44, label = "merged", type_tag = "string" }] },
      { id = 10, label = "Fail-Closed Shift-Left Verdict Gate", x = 1140, y = 0, input_ports = [{ id = 45, label = "stdin", type_tag = "string" }], output_ports = [{ id = 46, label = "stdout", type_tag = "string" }, { id = 47, label = "stderr", type_tag = "string" }, { id = 48, label = "exit", type_tag = "exitcode" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 1, target = 8 },
      { source = 1, target = 12 },
      { source = 1, target = 16 },
      { source = 1, target = 20 },
      { source = 1, target = 24 },
      { source = 1, target = 28 },
      { source = 1, target = 32 },
      { source = 5, target = 36 },
      { source = 9, target = 37 },
      { source = 13, target = 38 },
      { source = 17, target = 39 },
      { source = 21, target = 40 },
      { source = 25, target = 41 },
      { source = 29, target = 42 },
      { source = 33, target = 43 },
      { source = 44, target = 45 },
    ],
    configs = [
      make_shell 0 preflight_cmd 30 true,
      make_shell 1 octet_guard_cmd 30 true,
      make_shell 2 octet_seams_cmd 60 true,
      make_shell 3 vein_drift_cmd 120 true,
      make_shell 4 lattice_lint_cmd 60 true,
      make_shell 5 nostd_ratchet_cmd 60 true,
      make_shell 6 plan_lock_sync_cmd 30 true,
      make_shell 7 pure_core_guard_cmd 30 true,
      make_shell 8 shell_guard_cmd 30 true,
      make_merge 9 ["arm_octet_guard", "arm_octet_seams", "arm_vein_drift", "arm_lattice_lint", "arm_nostd_ratchet", "arm_plan_lock_sync", "arm_pure_core_guard", "arm_shell_guard"],
      make_shell 10 verdict_cmd 30 true,
    ],
    triggers = [],
  } | Workflow
)
