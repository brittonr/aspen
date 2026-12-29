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
let Port = { id | Number, label | String, type_tag | String } in
let Node = { id | Number, label | String, x | Number, y | Number, input_ports | Array Port, output_ports | Array Port } in
let Edge = { source | Number, target | Number } in
let EnvVar = { key | String, value | String } in
let SecretEnvVar = { name | String, provider | String, key | String, field | Array String, value | optional | Dyn } in
let ConditionBranch = { label | String, predicate | String } in
let SubworkflowInputMapping = { parent_input | String, child_input | String } in
let SubworkflowOutputMapping = { child_output | String, parent_output | String } in
let ApprovalAuthority = { profile | String, local_actors | Array String, accepted_abilities | Array String, prohibit_self_approval | Bool, delegated_policy_reference | Dyn } in
let ApprovalExpiry = { decision_ttl_millis | Number, resume_ttl_millis | Number, approval_must_be_fresh_at_resume | Bool, clock_source | String } in
let ApprovalReason = { required | Bool, identity_bound | Bool, max_bytes | Number } in
let ApprovalResumeValue = { name | String, type_tag | String } in
let ApprovalResume = { values | Array ApprovalResumeValue, credential_bindings | Array String } in
let ApprovalTerminal = { on_rejection | String, on_expiry | String } in
let ApprovalNodeConfig = { gate_id | String, safe_summary | String, selected_input_ports | Array String, required_artifacts | Array String, authority | ApprovalAuthority, expiry | ApprovalExpiry, reason | ApprovalReason, resume | ApprovalResume, terminal | ApprovalTerminal, required_non_claims | Array String } in
let NodeConfig = {
  node_id | Number,
  kind | String,
  runtime_kind | String,
  runtime_key | String,
  effect_policy | String,
  cache_policy | String,
  retry_policy | String,
  artifact_policy | String,
  command | String,
  cwd | Array String,
  env | Array EnvVar,
  secret_env | Array SecretEnvVar,
  http_method | String,
  url | String,
  headers | Array EnvVar,
  body | Array String,
  file_operation | String,
  file_path | String,
  file_content | Array String,
  overwrite | Bool,
  allowed_roots | Array String,
  image_path | String,
  image_allowed_roots | Array String,
  image_max_bytes | Number,
  agent_target | String,
  agent_prompt | String,
  agent_prompt_file | Array String,
  agent_output_mode | String,
  agent_model_hint | Array String,
  agent_tool_policy | String,
  agent_context_refs | Array String,
  agent_cwd | Array String,
  agent_session | Array String,
  condition_branches | Array ConditionBranch | default = [],
  merge_policy | String | default = "",
  merge_required_inputs | Array String | default = [],
  subworkflow_name | String | default = "",
  subworkflow_input_mappings | Array SubworkflowInputMapping | default = [],
  subworkflow_output_mappings | Array SubworkflowOutputMapping | default = [],
  approval | Array ApprovalNodeConfig | default = [],
  timeout_secs | Number,
  pipe_stdin | Bool,
}
in
let TriggerInputBinding = { input_label | String, source_kind | String, source_name | String, type_tag | String, required | Bool } in
let Trigger = { id | String, workflow_name | String, enabled | Bool, kind | String, webhook_method | String, webhook_path | String, webhook_content_types | Array String, auth_kind | String, auth_provider | String, auth_key | String, auth_field | Array String, auth_header | String, schedule_interval_secs | Number, schedule_next_run_epoch_ms | Number, schedule_missed_run_policy | String, input_bindings | Array TriggerInputBinding, overlap_policy | String, idempotency_policy | String, idempotency_json_pointer | String } in
let Meta = { name | String, description | String, created | String, modified | String } in
let Workflow = { meta | Meta, nodes | Array Node, edges | Array Edge, configs | Array NodeConfig, triggers | Array Trigger } in

let defaults = {
  effect_policy = "",
  cache_policy = "",
  retry_policy = "",
  artifact_policy = "",
  cwd = [],
  env = [],
  secret_env = [],
  http_method = "",
  url = "",
  headers = [],
  body = [],
  file_content = [],
  image_path = "",
  image_allowed_roots = [],
  image_max_bytes = 0,
  agent_target = "",
  agent_prompt = "",
  agent_prompt_file = [],
  agent_output_mode = "",
  agent_model_hint = [],
  agent_tool_policy = "",
  agent_context_refs = [],
  agent_cwd = [],
  agent_session = [],
  subworkflow_name = "",
  subworkflow_input_mappings = [],
  subworkflow_output_mappings = [],
  approval = [],
}
in
let make_shell = fun id cmd timeout pipe =>
  defaults
  & {
    node_id = id,
    kind = "shell",
    runtime_kind = "shell",
    runtime_key = "default",
    command = cmd,
    file_operation = "",
    file_path = "",
    overwrite = false,
    allowed_roots = [],
    condition_branches = [],
    merge_policy = "",
    merge_required_inputs = [],
    timeout_secs = timeout,
    pipe_stdin = pipe,
  }
in
let make_file = fun id op path root_name do_overwrite =>
  defaults
  & {
    node_id = id,
    kind = "file",
    runtime_kind = "file",
    runtime_key = op,
    command = "",
    file_operation = op,
    file_path = path,
    overwrite = do_overwrite,
    allowed_roots = [root_name],
    condition_branches = [],
    merge_policy = "",
    merge_required_inputs = [],
    timeout_secs = 0,
    pipe_stdin = false,
  }
in
let make_merge = fun id req_inputs =>
  defaults
  & {
    node_id = id,
    kind = "merge",
    runtime_kind = "merge",
    runtime_key = "default",
    command = "",
    file_operation = "",
    file_path = "",
    overwrite = false,
    allowed_roots = [],
    condition_branches = [],
    merge_policy = "collect",
    merge_required_inputs = req_inputs,
    timeout_secs = 0,
    pipe_stdin = false,
  }
in
let make_condition = fun id branches =>
  defaults
  & {
    node_id = id,
    kind = "condition",
    runtime_kind = "condition",
    runtime_key = "default",
    command = "",
    file_operation = "",
    file_path = "",
    overwrite = false,
    allowed_roots = [],
    condition_branches = branches,
    merge_policy = "",
    merge_required_inputs = [],
    timeout_secs = 0,
    pipe_stdin = false,
  }
in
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
