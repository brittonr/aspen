# Locked Lattice golden multi-host & hermetic NixOS-VM qualification DAG for Aspen/Molten.
#
# Zero Python or Bash multi-stage orchestration glue: every execution node invokes an explicit
# compiled Rust executable (`aspen`, `molten`, `chaoscontrol-explore`, `chaoscontrol-replay`),
# while iteration across coupled arms, barriers, failure retention, and pass/fail promotion gates
# reside natively in the Lattice DAG.
#
# Verify & execute from an empty isolated `data_dir`:
#   nickel format --check workflows/lattice.ncl workflows/golden-multihost-fabric.ncl
#   nickel export --format json workflows/golden-multihost-fabric.ncl > /dev/null
#   lattice --config workflows/lattice.ncl --data-dir <empty_dir> import workflows/golden-multihost-fabric.ncl
#   lattice --config workflows/lattice.ncl --data-dir <empty_dir> authority inspect golden-multihost-fabric
#   lattice --config workflows/lattice.ncl --data-dir <empty_dir> run golden-multihost-fabric --output json
#
# r[impl molten.testing_harness.lattice_golden_multihost_workflow]
# r[impl molten.consensus.multihost_dynamic_raft_qualification]
# r[impl molten.addressable_actor.cross_host_wasm_failover_proof]
# r[impl molten.capability_qualification.native_cross_host_producers]
let Schema = import "schema.ncl" in
let Workflow = Schema.Workflow in
let make_shell = Schema.make_shell in
let make_file = Schema.make_file in
let make_merge = Schema.make_merge in
let make_condition = Schema.make_condition in
let shell_ports = fun base =>
  {
    input_ports = [{ id = base, label = "stdin", type_tag = "string" }],
    output_ports = [
      { id = base + 1, label = "stdout", type_tag = "string" },
      { id = base + 2, label = "stderr", type_tag = "string" },
      { id = base + 3, label = "exit", type_tag = "exitcode" },
    ],
  }
in
let file_ports = fun base =>
  {
    input_ports = [{ id = base, label = "content", type_tag = "string" }],
    output_ports = [
      { id = base + 1, label = "content", type_tag = "string" },
      { id = base + 2, label = "metadata", type_tag = "json" },
      { id = base + 3, label = "bytes_written", type_tag = "string" },
    ],
  }
in

# Five coupled golden fabric qualification arms iterated natively in Nickel.
# Every command invokes a compiled Rust executable directly (zero Python/Bash glue).
let qualification_arms = [
  {
    id = "raft_dynamic",
    label = "Arm 0: live-raft-dynamic-v1 3->4->3 + Faults + single-member-disk-loss",
    cmd = "molten reliability campaign --profile live-raft-dynamic-v1 --reconfiguration 3-4-3 --require-single-member-disk-loss --output json",
    timeout = 900,
  },
  {
    id = "chaoscontrol_explore",
    label = "Arm 1: ChaosControl Multi-VM Deterministic Fault Explorer",
    cmd = "chaoscontrol-explore --profile live-raft-dynamic-v1 --faults partition,sigkill,vm-reboot,single-member-disk-loss --output json",
    timeout = 900,
  },
  {
    id = "federated_dataspace",
    label = "Arm 2: Federated Dataspace Per-Facet Disconnect Retraction",
    cmd = "aspen dataspace verify-retraction --per-facet --output json",
    timeout = 600,
  },
  {
    id = "wasm_actor_failover",
    label = "Arm 3: Cross-Host Wasm Actor Failover (Caller A, Owner B->C->B)",
    cmd = "aspen actor verify-failover --caller host-a --initial-owner host-b --failover-owner host-c --return-owner host-b --require-exactly-once --require-stale-owner-denial --output json",
    timeout = 600,
  },
  {
    id = "observability_replay",
    label = "Arm 4: Live Observability + ReplayComplete Capture -> Empty-Root Offline Debug",
    cmd = "chaoscontrol-replay --require-replay-complete --empty-root --network-disabled --output json",
    timeout = 600,
  },
]
in

let arm_nodes =
  std.array.map_with_index
    (fun idx arm => { id = 2 + idx, label = arm.label, x = 760, y = (idx - 2) * 140 } & shell_ports (100 + idx * 4))
    qualification_arms
in
let arm_configs =
  std.array.map_with_index (fun idx arm => make_shell (2 + idx) arm.cmd arm.timeout true) qualification_arms
in
let merge_input_ports =
  std.array.map_with_index (fun idx arm => { id = 200 + idx, label = "arm_" ++ arm.id, type_tag = "any" }) qualification_arms
in
let merge_required_inputs = std.array.map (fun arm => "arm_" ++ arm.id) qualification_arms in
let fanout_edges =
  std.array.map_with_index (fun idx _arm => { source = 5, target = 100 + idx * 4 }) qualification_arms
in
let fanin_edges =
  std.array.map_with_index (fun idx _arm => { source = 100 + idx * 4 + 1, target = 200 + idx }) qualification_arms
in
let preflight_cmd = "aspen verify net --advisory-only --output json" in
let verify_bundle_cmd = "aspen harness verify-dynamic-evidence-bundle --require-physical-placement-readback --reject-patchbay --reject-loopback --output json" in

({
  meta = {
    name = "golden-multihost-fabric",
    description = "Locked Lattice golden multi-host & NixOS-VM qualification DAG (zero Python/Bash glue): reads bound dynamic environment declaration -> advisory aspen verify net preflight -> 5 parallel coupled fabric arms (live-raft-dynamic-v1 3->4->3 + single-member-disk-loss, chaoscontrol-explore, federated dataspace per-facet retraction, cross-host Wasm actor failover Caller A Owner B->C->B, and live observability ReplayComplete capture + empty-root offline chaoscontrol-replay) -> barrier collect -> verify-dynamic-evidence-bundle & per-family provenance gate -> fail-closed promotion vs raw failure diagnostic retention.",
    created = "2026-12-28T21:00:00+00:00",
    modified = "2026-12-28T21:00:00+00:00",
  },
  nodes =
    [
      { id = 0, label = "Read Dynamic Environment Declaration (declaration root)", x = 0, y = 0 } & file_ports 0,
      { id = 1, label = "Preflight: Read-Only aspen verify net (Relay, NAT, Direct Path)", x = 380, y = 0 } & shell_ports 4,
    ]
    @ arm_nodes
    @ [
      { id = 7, label = "Barrier: Collect All 5 Coupled Qualification Arms", x = 1140, y = 0, input_ports = merge_input_ports, output_ports = [{ id = 250, label = "merged", type_tag = "any" }] },
      { id = 8, label = "Verify Dynamic Evidence Bundle & Per-Family Provenance Gate", x = 1520, y = 0 } & shell_ports 300,
      { id = 9, label = "Fail-Closed Promotion Gate (PROMOTION_GATE=PASS vs FAIL)", x = 1900, y = 0, input_ports = [{ id = 310, label = "value", type_tag = "any" }], output_ports = [{ id = 311, label = "promote", type_tag = "any" }, { id = 312, label = "retain_failure", type_tag = "any" }] },
      { id = 10, label = "Write Verified Qualification Receipt (evidence root)", x = 2280, y = -120 } & file_ports 320,
      { id = 11, label = "Retain Raw Failure Diagnostics, Zero Promotion (diagnostics root)", x = 2280, y = 120 } & file_ports 330,
    ],
  edges =
    [{ source = 1, target = 4 }]
    @ fanout_edges
    @ fanin_edges
    @ [
      { source = 250, target = 300 },
      { source = 301, target = 310 },
      { source = 311, target = 320 },
      { source = 312, target = 330 },
    ],
  configs =
    [
      make_file 0 "read" "dynamic-environment-declaration.json" "declaration" false,
      make_shell 1 preflight_cmd 120 true,
    ]
    @ arm_configs
    @ [
      make_merge 7 merge_required_inputs,
      make_shell 8 verify_bundle_cmd 300 true,
      make_condition
        9
        [
          { label = "promote", predicate = "contains:PROMOTION_GATE=PASS" },
          { label = "retain_failure", predicate = "contains:PROMOTION_GATE=FAIL" },
        ],
      make_file 10 "write" "golden-multihost-fabric-evidence.json" "evidence" true,
      make_file 11 "write" "golden-multihost-fabric-failure-diagnostics.json" "diagnostics" true,
    ],
  triggers = [],
}
) | Workflow
