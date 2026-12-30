# Typed Nickel contract for deterministic Aspen/Molten 100x assurance benchmarks.
let Exact = fun expected => std.contract.from_predicate (fun value => value == expected) in
let Integer = fun low high => std.contract.from_predicate (fun x =>
  std.is_number x && x >= low && x <= high && std.number.floor x == x) in
let AtLeast = fun floor => std.contract.from_predicate (fun x => std.is_number x && x >= floor) in
let NonEmpty = std.contract.from_predicate (fun xs => std.array.length xs >= 1) in
let ratchet = {
  required_no_std_cores = 20,
  min_raft_core_tests_passed = 100,
  min_raft_runtime_tests_passed = 4,
  min_raft_pass_rate = 1,
  max_raft_wall_ms = 180000,
  max_vein_cross_repo_seams = 500,
} in
{
  Ratchet = ratchet,
  Cohort = {
    schema | Exact "molten.100x.benchmark.v1",
    seed | Integer 1 4294967295,
    pure_no_std_cores | Array String | NonEmpty,
    forbidden_core_deps | Array String | NonEmpty,
    raft_crates | Array String | NonEmpty,
    vein_peer_repos | Array String,
    vein_max_matches | Integer 10 5000,
    tla_spec_dir | String,
    onixos_iroh_chaos | {
      onixos_modules_candidates | Array String | NonEmpty,
      required_onixos_modules | Array String | NonEmpty,
      iroh_transport_source | String,
      chaoscontrol_gate_workflow | String,
      chaoscontrol_cohort_candidates | Array String | NonEmpty,
      required_fault_invariants | Array String | NonEmpty,
    },
    thresholds | {
      required_no_std_cores | AtLeast ratchet.required_no_std_cores,
      min_raft_core_tests_passed | AtLeast ratchet.min_raft_core_tests_passed,
      min_raft_runtime_tests_passed | AtLeast ratchet.min_raft_runtime_tests_passed,
      min_raft_pass_rate | Exact 1,
      max_raft_wall_ms | Integer 1000 600000,
      max_vein_cross_repo_seams | Integer 0 5000,
    },
  },
}
