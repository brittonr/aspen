# Typed Lattice 11-node outer autonomous factory loop DAG for Aspen/Molten (brittonr/aspen):
#   Node 0  : Preflight & Pull Actionable Kiln Work
#             (`GET /v1/work?repo=brittonr/aspen&actionable_only=true&compact=true`)
#   Node 1  : Route Work Item (`FACTORY_ROUTE=ARENA` vs `HILLCLIMB` vs `IDLE`)
#   Node 2  : Arena Dispatch Arm (architectural Cairn breakthroughs via `molten-arena`)
#   Node 3  : Hillclimb Dispatch Arm (narrow Pareto improvements via `molten-hillclimb`)
#   Node 4  : Idle Receipt Arm (`FACTORY_VERDICT=IDLE`)
#   Node 5  : Gate Arena Outcome (`FACTORY_OUTCOME=PASS` vs `FAIL`)
#   Node 6  : Gate Hillclimb Outcome (`FACTORY_OUTCOME=PASS` vs `FAIL`)
#   Node 7  : Enqueue Verified Arena Winner to Kiln Merge Train
#   Node 8  : Emit `kiln.failure-trace.v1` + Mneme Recall/Record (Arena Failure)
#   Node 9  : Enqueue Verified Hillclimb Winner to Kiln Merge Train
#   Node 10 : Emit `kiln.failure-trace.v1` + Mneme Recall/Record (Hillclimb Failure)
#
# Validate with:
#   lattice import workflows/molten-factory-loop.ncl
#   lattice authority inspect molten-factory-loop
#
# Run with:
#   lattice run --allow-local-effects molten-factory-loop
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
let NodeConfig = { node_id | Number, kind | String, runtime_kind | String, runtime_key | String, effect_policy | String, cache_policy | String, retry_policy | String, artifact_policy | String, command | String, cwd | Array String, env | Array EnvVar, secret_env | Array SecretEnvVar, http_method | String, url | String, headers | Array EnvVar, body | Array String, file_operation | String, file_path | String, file_content | Array String, overwrite | Bool, allowed_roots | Array String, image_path | String, image_allowed_roots | Array String, image_max_bytes | Number, agent_target | String, agent_prompt | String, agent_prompt_file | Array String, agent_output_mode | String, agent_model_hint | Array String, agent_tool_policy | String, agent_context_refs | Array String, agent_cwd | Array String, agent_session | Array String, condition_branches | Array ConditionBranch | default = [], merge_policy | String | default = "", merge_required_inputs | Array String | default = [], subworkflow_name | String | default = "", subworkflow_input_mappings | Array SubworkflowInputMapping | default = [], subworkflow_output_mappings | Array SubworkflowOutputMapping | default = [], approval | Array ApprovalNodeConfig | default = [], timeout_secs | Number, pipe_stdin | Bool } in
let TriggerInputBinding = { input_label | String, source_kind | String, source_name | String, type_tag | String, required | Bool } in
let Trigger = { id | String, workflow_name | String, enabled | Bool, kind | String, webhook_method | String, webhook_path | String, webhook_content_types | Array String, auth_kind | String, auth_provider | String, auth_key | String, auth_field | Array String, auth_header | String, schedule_interval_secs | Number, schedule_next_run_epoch_ms | Number, schedule_missed_run_policy | String, input_bindings | Array TriggerInputBinding, overlap_policy | String, idempotency_policy | String, idempotency_json_pointer | String } in
let Meta = { name | String, description | String, created | String, modified | String } in
let Workflow = { meta | Meta, nodes | Array Node, edges | Array Edge, configs | Array NodeConfig, triggers | Array Trigger } in
let make_shell = fun id cmd timeout pipe => {
  node_id = id, kind = "shell", runtime_kind = "shell", runtime_key = "default",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = cmd, cwd = [], env = [], secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "", file_path = "", file_content = [], overwrite = false, allowed_roots = [],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [], merge_policy = "", merge_required_inputs = [],
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = timeout, pipe_stdin = pipe,
} in
let make_condition = fun id branches => {
  node_id = id, kind = "condition", runtime_kind = "condition", runtime_key = "default",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = "", cwd = [], env = [], secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "", file_path = "", file_content = [], overwrite = false, allowed_roots = [],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = branches,
  merge_policy = "", merge_required_inputs = [],
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = 0, pipe_stdin = false,
} in
let fl_script = "workflows/scripts/molten-factory-loop.nu" in
let pull_cmd = "nu --stdin \"%{fl_script}\" pull" in
let run_arena_cmd = "nu --stdin \"%{fl_script}\" run-arena" in
let run_hillclimb_cmd = "nu --stdin \"%{fl_script}\" run-hillclimb" in
let idle_cmd = "nu --stdin \"%{fl_script}\" idle" in
let enqueue_cmd = "nu --stdin \"%{fl_script}\" enqueue-merge-train" in
let fail_trace_cmd = "nu --stdin \"%{fl_script}\" emit-failure-trace" in
(
  {
    meta = {
      name = "molten-factory-loop",
      description = "Outer autonomous software-factory Lattice DAG for brittonr/aspen: pulls actionable work from Kiln (GET /v1/work?repo=brittonr/aspen&actionable_only=true&compact=true), routes architectural breakthroughs to molten-arena and narrow Pareto tasks to molten-hillclimb, emits kiln.failure-trace.v1 + mneme negative memory on failures, and enqueues verified winners into Kiln's merge train.",
      created = "2026-12-09T19:00:00+00:00",
      modified = "2026-12-09T19:00:00+00:00",
    },
    nodes = [
      { id = 0, label = "Preflight & Pull Kiln Work (brittonr/aspen)", x = 0, y = 0, input_ports = [{ id = 0, label = "stdin", type_tag = "string" }], output_ports = [{ id = 1, label = "stdout", type_tag = "string" }, { id = 2, label = "stderr", type_tag = "string" }, { id = 3, label = "exit", type_tag = "exitcode" }] },
      { id = 1, label = "Route Work Item (ARENA vs HILLCLIMB vs IDLE)", x = 360, y = 0, input_ports = [{ id = 4, label = "value", type_tag = "any" }], output_ports = [{ id = 5, label = "arena", type_tag = "any" }, { id = 6, label = "hillclimb", type_tag = "any" }, { id = 7, label = "idle", type_tag = "any" }] },
      { id = 2, label = "Dispatch Arena Breakthrough (molten-arena + molten-100x-verify)", x = 740, y = -220, input_ports = [{ id = 8, label = "stdin", type_tag = "string" }], output_ports = [{ id = 9, label = "stdout", type_tag = "string" }, { id = 10, label = "stderr", type_tag = "string" }, { id = 11, label = "exit", type_tag = "exitcode" }] },
      { id = 3, label = "Dispatch Pareto Hillclimb (molten-hillclimb + molten-100x-verify)", x = 740, y = 40, input_ports = [{ id = 12, label = "stdin", type_tag = "string" }], output_ports = [{ id = 13, label = "stdout", type_tag = "string" }, { id = 14, label = "stderr", type_tag = "string" }, { id = 15, label = "exit", type_tag = "exitcode" }] },
      { id = 4, label = "Emit Idle Receipt (FACTORY_VERDICT=IDLE)", x = 740, y = 260, input_ports = [{ id = 16, label = "stdin", type_tag = "string" }], output_ports = [{ id = 17, label = "stdout", type_tag = "string" }, { id = 18, label = "stderr", type_tag = "string" }, { id = 19, label = "exit", type_tag = "exitcode" }] },
      { id = 5, label = "Gate Arena Outcome (PASS vs FAIL)", x = 1120, y = -220, input_ports = [{ id = 20, label = "value", type_tag = "any" }], output_ports = [{ id = 21, label = "pass", type_tag = "any" }, { id = 22, label = "fail", type_tag = "any" }] },
      { id = 6, label = "Gate Hillclimb Outcome (PASS vs FAIL)", x = 1120, y = 40, input_ports = [{ id = 23, label = "value", type_tag = "any" }], output_ports = [{ id = 24, label = "pass", type_tag = "any" }, { id = 25, label = "fail", type_tag = "any" }] },
      { id = 7, label = "Enqueue Verified Arena Winner to Kiln Merge Train", x = 1500, y = -320, input_ports = [{ id = 26, label = "stdin", type_tag = "string" }], output_ports = [{ id = 27, label = "stdout", type_tag = "string" }, { id = 28, label = "stderr", type_tag = "string" }, { id = 29, label = "exit", type_tag = "exitcode" }] },
      { id = 8, label = "Emit kiln.failure-trace.v1 & Mneme (Arena Failure)", x = 1500, y = -120, input_ports = [{ id = 30, label = "stdin", type_tag = "string" }], output_ports = [{ id = 31, label = "stdout", type_tag = "string" }, { id = 32, label = "stderr", type_tag = "string" }, { id = 33, label = "exit", type_tag = "exitcode" }] },
      { id = 9, label = "Enqueue Verified Hillclimb Winner to Kiln Merge Train", x = 1500, y = 0, input_ports = [{ id = 34, label = "stdin", type_tag = "string" }], output_ports = [{ id = 35, label = "stdout", type_tag = "string" }, { id = 36, label = "stderr", type_tag = "string" }, { id = 37, label = "exit", type_tag = "exitcode" }] },
      { id = 10, label = "Emit kiln.failure-trace.v1 & Mneme (Hillclimb Failure)", x = 1500, y = 180, input_ports = [{ id = 38, label = "stdin", type_tag = "string" }], output_ports = [{ id = 39, label = "stdout", type_tag = "string" }, { id = 40, label = "stderr", type_tag = "string" }, { id = 41, label = "exit", type_tag = "exitcode" }] },
    ],
    edges = [
      { source = 1, target = 4 },
      { source = 5, target = 8 },
      { source = 6, target = 12 },
      { source = 7, target = 16 },
      { source = 9, target = 20 },
      { source = 13, target = 23 },
      { source = 21, target = 26 },
      { source = 22, target = 30 },
      { source = 24, target = 34 },
      { source = 25, target = 38 },
    ],
    configs = [
      make_shell 0 pull_cmd 120 true,
      make_condition 1 [
        { label = "arena", predicate = "contains:FACTORY_ROUTE=ARENA" },
        { label = "hillclimb", predicate = "contains:FACTORY_ROUTE=HILLCLIMB" },
        { label = "idle", predicate = "contains:FACTORY_ROUTE=IDLE" },
      ],
      make_shell 2 run_arena_cmd 1800 true,
      make_shell 3 run_hillclimb_cmd 1200 true,
      make_shell 4 idle_cmd 60 true,
      make_condition 5 [
        { label = "pass", predicate = "contains:FACTORY_OUTCOME=PASS" },
        { label = "fail", predicate = "contains:FACTORY_OUTCOME=FAIL" },
      ],
      make_condition 6 [
        { label = "pass", predicate = "contains:FACTORY_OUTCOME=PASS" },
        { label = "fail", predicate = "contains:FACTORY_OUTCOME=FAIL" },
      ],
      make_shell 7 enqueue_cmd 180 true,
      make_shell 8 fail_trace_cmd 180 true,
      make_shell 9 enqueue_cmd 180 true,
      make_shell 10 fail_trace_cmd 180 true,
    ],
    triggers = [],
  }
) | Workflow
