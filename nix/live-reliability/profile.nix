# OnixOS LiveProfile v2 for the Molten campaign. OnixOS fills the hook executable, argv, product
# profile path and client bindings; the runner measures the checker image. One fault: the first
# member is partitioned from the other two for the selected Molten partition's `duration_ms`.
{
  lib,
  names,
  runId,
  checker,
  register,
  partitionMs ? 5000,
  # Molten's canonical reference of `register` (BLAKE3 over canonical Preserves, as
  # `molten reliability generate --metadata` reports it). `molten reliability import` admits a
  # history only when its workload profile and semantic profile ID are exactly this reference.
  profileRef,
}:
let
  callTimeoutMs = 15000;
  # The importer bounds the checker search by every attempt the plan may issue.
  attempts = register.operations * register.evidence.max_attempts_per_operation;
in
{
  schema = "onixos.live-reliability-profile.v2";
  profile_id = "molten-register-partition";
  cluster = {
    cluster_id = "molten-live-cohort";
    target_class = "disposable_vm";
    node_ids = names;
  };
  build = {
    inventory_ref = "nixos-test-driver:molten-live-reliability";
    build_ref = "molten-startup-source-binding";
    deployment_entrypoint = "nixos-test-driver";
  };
  adapter = {
    adapter_id = "molten-coordination";
    transport = "onixos.live-client.v1";
    semantic_sources = [ "public-client" ];
    timeout_ticks = callTimeoutMs;
    hook = {
      protocol = "onixos.live-client.v1";
      call_timeout_ms = callTimeoutMs;
    };
  };
  generator = {
    generator_id = "molten-live-register-generator";
    inherit (register) seed;
    corpus = [
      {
        op = "write";
        value_shape = "integer";
      }
      {
        op = "read";
        value_shape = "integer";
      }
    ];
    weights = {
      write = register.write_weight;
      read = register.read_weight;
    };
    clients = builtins.length register.clients;
    inherit (register) concurrency;
    max_operations = register.operations;
  };
  client = {
    client_id = "molten-public-client";
    timeout_ticks = callTimeoutMs;
  };
  faults = [
    {
      fault_id = "partition-${lib.head names}";
      class = "network_partition";
      target_node = lib.head names;
      capability = "ssh_network";
      hold_ms = partitionMs;
      partition = {
        left = [ (lib.head names) ];
        right = lib.tail names;
      };
    }
  ];
  phases = {
    control_ticks = 120000;
    fault_ticks = 120000;
    heal_ticks = 60000;
    recovery_horizon_ticks = 120000;
    final_observation_ticks = 60000;
    teardown_ticks = 60000;
  };
  recovery = {
    require_all_endpoints = true;
    preconditions = [ "public-ready" ];
    max_wait_ticks = 60000;
    stable_observations = register.recovery.stable_membership_observations;
  };
  semantic = {
    workload_profile = profileRef;
    profile_id = profileRef;
    model = "register";
    independent_key_decomposition = false;
    bounds = {
      max_operations = attempts;
      max_states = register.evidence.checker_states;
      max_branches = register.evidence.checker_branches;
      max_depth = attempts;
      max_memo_bytes = register.evidence.checker_memo_bytes;
      max_reductions = register.evidence.checker_reductions;
    };
  };
  checkers = [
    {
      checker_id = "chaoscontrol-native";
      lane = "chaos_control_native";
      executable_ref = "${checker}/bin/semantic-history-contract";
      # The runner measures the controller's checker image and replaces this before the rail runs.
      executable_blake3 = "blake3:${lib.fixedWidthString 64 "0" ""}";
      model_ref = "register";
      outcome_semantics = "ok-fail-info-pending";
    }
  ];
  artifact_budget = {
    max_artifacts = 64;
    max_artifact_bytes = 67108864;
  };
  authority = {
    grant_ref = "disposable:molten-live-reliability";
    run_scope_id = runId;
    expires_tick = 86400000;
  };
  non_claims = [
    "no-deterministic-replay-proof"
    "no-exhaustive-fault-coverage"
    "no-physical-power-loss-proof"
    "no-checker-soundness-proof"
    "no-system-correctness-proof"
    "no-production-availability-proof"
    "no-release-eligibility"
    "no-multi-host-or-production-cluster-proof"
  ];
}
