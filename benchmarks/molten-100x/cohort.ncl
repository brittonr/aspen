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
    "../kiln",
    "../mantle",
    "../../OnixResearch/kiln",
    "../../OnixResearch/mantle",
  ],
  vein_max_matches = 200,
  tla_spec_dir = "verification/tla",
  onixos_iroh_chaos = {
    onixos_modules_candidates = [
      "../onixos",
      "../../OnixResearch/onixos",
      "../onix-modules",
      "../../onix-modules",
    ],
    required_onixos_modules = [
      "modules/iroh-fleet.ncl",
      "modules/molten-node.ncl",
    ],
    iroh_transport_source = "crates/molten-raft-runtime/src/transport.rs",
    chaoscontrol_gate_workflow = "workflows/molten-chaoscontrol-gate.ncl",
    chaoscontrol_cohort_candidates = [
      "../chaoscontrol/contracts/onixos-fleet-cohort/profile.ncl",
      "../../OnixResearch/chaoscontrol/contracts/onixos-fleet-cohort/profile.ncl",
    ],
    required_fault_invariants = [
      "kiln-raft-fencing",
      "aspen-molten-raft-consensus-snapshot",
      "grub-trial-rollback",
      "zero-downtime-drain",
      "mantle-cas-blake3-corruption-rejection",
      "iroh-only-liveness",
    ],
  },
  thresholds = {
    required_no_std_cores = Contract.Ratchet.required_no_std_cores,
    min_raft_core_tests_passed = Contract.Ratchet.min_raft_core_tests_passed,
    min_raft_runtime_tests_passed = Contract.Ratchet.min_raft_runtime_tests_passed,
    min_raft_pass_rate = Contract.Ratchet.min_raft_pass_rate,
    max_raft_wall_ms = Contract.Ratchet.max_raft_wall_ms,
    max_vein_cross_repo_seams = Contract.Ratchet.max_vein_cross_repo_seams,
  },
} | Contract.Cohort
