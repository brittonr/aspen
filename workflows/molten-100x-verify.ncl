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
let make_merge = fun id req_inputs => {
  node_id = id, kind = "merge", runtime_kind = "merge", runtime_key = "default",
  effect_policy = "", cache_policy = "", retry_policy = "", artifact_policy = "",
  command = "", cwd = [], env = [], secret_env = [],
  http_method = "", url = "", headers = [], body = [],
  file_operation = "", file_path = "", file_content = [], overwrite = false, allowed_roots = [],
  image_path = "", image_allowed_roots = [], image_max_bytes = 0,
  agent_target = "", agent_prompt = "", agent_prompt_file = [], agent_output_mode = "",
  agent_model_hint = [], agent_tool_policy = "", agent_context_refs = [], agent_cwd = [], agent_session = [],
  condition_branches = [], merge_policy = "collect", merge_required_inputs = req_inputs,
  subworkflow_name = "", subworkflow_input_mappings = [], subworkflow_output_mappings = [], approval = [],
  timeout_secs = 0, pipe_stdin = false,
} in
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
