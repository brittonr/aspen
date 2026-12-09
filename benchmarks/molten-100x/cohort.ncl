# Canonical deterministic benchmark cohort for Aspen/Molten 100x assurance.
let Contract = import "contract.ncl" in
{
  schema = "molten.100x.benchmark.v1",
  seed = 20261209,
  pure_no_std_cores = [
    "molten-raft-core",
    "molten-core",
    "molten-coordination-core",
    "molten-job-dag-core",
    "molten-dataspace-core",
    "molten-capability-authority-core",
    "molten-runtime-admission-core",
  ],
  forbidden_core_deps = [
    "tokio",
    "iroh",
    "redb",
    "wasmtime",
    "steel-core",
    "nickel-lang-core",
  ],
  raft_crates = [
    "molten-raft-core",
    "molten-raft-runtime",
  ],
  vein_peer_repos = [
    "/home/brittonr/git/OnixResearch/kiln",
    "/home/brittonr/git/OnixResearch/mantle",
  ],
  vein_max_matches = 200,
  tla_spec_dir = "verification/tla",
  thresholds = {
    required_no_std_cores = Contract.Ratchet.required_no_std_cores,
    min_raft_core_tests_passed = Contract.Ratchet.min_raft_core_tests_passed,
    min_raft_runtime_tests_passed = Contract.Ratchet.min_raft_runtime_tests_passed,
    min_raft_pass_rate = Contract.Ratchet.min_raft_pass_rate,
    max_raft_wall_ms = Contract.Ratchet.max_raft_wall_ms,
    max_vein_cross_repo_seams = Contract.Ratchet.max_vein_cross_repo_seams,
  },
} | Contract.Cohort
