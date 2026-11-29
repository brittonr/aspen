# Negative acceleration descriptor fixtures. `checks.consensus-fastpath-model-profile` exports each
# case with `--field` and requires it to fail; `control` applies the same contracts to the
# unmodified descriptor and must pass, so each failure comes from its one mutation.
# r[verify molten.consensus.fast_path_acceleration.profile]
# r[verify molten.consensus.fast_path_acceleration.nonclaims]
let Contracts = import "acceleration-contracts.ncl" in
let Profile = import "acceleration-profile.ncl" in
let Three = Profile.three_replica in
let check = fun mutation => (Three & mutation) | Contracts.Descriptor in
{
  control = Three | Contracts.Descriptor,
  production_selection = check { environment.selection | force = "production" },
  live_selection = check { environment.selection | force = "live" },
  wrong_base = check { base.implementation_profile | force = "in-process-raft-control-registry-v1" },
  defaulted_enablement = (std.record.remove "enablement" Three) | Contracts.Descriptor,
  defaulted_selection = (Profile.selection & { selection_source | force = "registry-default" }) | Contracts.Selection,
  dynamic_membership = check { capabilities.membership | force = "dynamic" },
  byzantine_faults = check { capabilities.fault_model | force = "byzantine" },
  interactive_transactions = check { capabilities.interactive_transactions | force = true },
  range_commands = check { capabilities.command_classes | force = ["point-read", "range"] },
  claim_overreach = check { claim_profile | force = "production-admitted" },
  dropped_non_claim = check { non_claims | force = ["no-performance-proof"] },
  fallback_substitution = check {
    fallback.base_implementation_profile | force = "in-process-raft-control-registry-v1"
  },
  missing_model = check { evidence.model_profile | force = "five-replica-fastpath-hazards-v1" },
  weakened_recovery = check { quorum_recovery.recovery_before_new_view | force = false },
  unknown_classifier = check { conflict_contract.classifier | force = "opaque-callback" },
}
