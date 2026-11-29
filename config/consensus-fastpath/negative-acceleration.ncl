# Negative acceleration descriptor and service-profile fixtures. `checks.consensus-fastpath-model-profile`
# exports each case with `--field` and requires it to fail; `control` applies the same contracts to the
# unmodified descriptors and service profiles and must pass, so each failure comes from its one mutation.
# r[verify molten.consensus.fast_path_acceleration.profile]
# r[verify molten.consensus.fast_path_acceleration.compatibility]
# r[verify molten.consensus.fast_path_acceleration.nonclaims]
let Contracts = import "acceleration-contracts.ncl" in
let Profile = import "acceleration-profile.ncl" in
let Three = Profile.three_replica in
let Five = Profile.five_replica in
let ThreeService = Profile.three_replica_service in
let ThreeVoterBase = "live-raft-static-v1" in
let FiveVoterBase = "live-raft-static-5-v1" in
let check = fun mutation => (Three & mutation) | Contracts.Descriptor in
let check_service = fun mutation => (ThreeService & mutation) | Contracts.Service in
let rebase = fun implementation => {
  base.implementation_profile | force = implementation,
  fallback.base_implementation_profile | force = implementation,
} in
{
  control = {
    three = Three | Contracts.Descriptor,
    five = Five | Contracts.Descriptor,
    three_service = ThreeService | Contracts.Service,
    five_service = Profile.five_replica_service | Contracts.Service,
  },
  production_selection = check { environment.selection | force = "production" },
  live_selection = check { environment.selection | force = "live" },
  wrong_base = check { base.implementation_profile | force = "in-process-raft-control-registry-v1" },
  five_replica_on_three_voter_base = (Five & rebase ThreeVoterBase) | Contracts.Descriptor,
  three_replica_on_five_voter_base = (Three & rebase FiveVoterBase) | Contracts.Descriptor,
  defaulted_enablement = (std.record.remove "enablement" Three) | Contracts.Descriptor,
  defaulted_selection = (Profile.selection & { selection_source | force = "registry-default" }) | Contracts.Selection,
  dynamic_membership = check { capabilities.membership | force = "dynamic" },
  leadership_transfer = check { capabilities.leadership_transfer | force = true },
  byzantine_faults = check { capabilities.fault_model | force = "byzantine" },
  interactive_transactions = check { capabilities.interactive_transactions | force = true },
  cross_group_atomicity = check { capabilities.cross_group_atomicity | force = true },
  range_commands = check { capabilities.command_classes | force = ["point-read", "range"] },
  lease_reads = check { capabilities.read_modes | force = ["log-ordered", "lease-local"] },
  claim_overreach = check { claim_profile | force = "production-admitted" },
  dropped_non_claim = check { non_claims | force = ["no-performance-proof"] },
  fallback_substitution = check {
    fallback.base_implementation_profile | force = "in-process-raft-control-registry-v1"
  },
  missing_model = check { evidence.model_profile | force = "five-replica-fastpath-hazards-v1" },
  weakened_recovery = check { quorum_recovery.recovery_before_new_view | force = false },
  unknown_classifier = check { conflict_contract.classifier | force = "opaque-callback" },
  service_dynamic_membership = check_service { replica.membership | force = "dynamic" },
  service_dropped_denial = check_service {
    denied_capabilities | force = std.array.filter (fun capability => capability != "leadership-transfer")
      Contracts.denied_capabilities
  },
  service_base_mismatch = check_service { replica.implementation_profile | force = FiveVoterBase },
  service_placement_mismatch = check_service { replica.placement_ref | force = "static-five-replica-placement-v1" },
  service_voter_mismatch = check_service { replica.voters | force = ["node-0", "node-1", "node-9"] },
  service_zero_config_epoch = check_service { replica.config_epoch | force = 0 },
  service_group_mismatch = check_service { group_ref | force = "molten-kv-five-replica-group" },
  service_stale_selection = check_service { selection.generation | force = 2 },
  service_defaulted_selection = check_service { selection.selection_source | force = "registry-default" },
}
