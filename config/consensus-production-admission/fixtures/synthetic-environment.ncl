# Contract fixture only: a synthetic environment policy that satisfies the policy contract. It is
# not part of the registration, and its startup source binding names no real runtime, so it admits
# nothing.
let Contracts = import "../contracts.ncl" in
let Registration = import "../registration.ncl" in
let SyntheticRef = "blake3:1111111111111111111111111111111111111111111111111111111111111111" in
let SyntheticBinding = "blake3:3333333333333333333333333333333333333333333333333333333333333333" in
let Bind = fun class => { field = class, value = SyntheticRef } in
let Policy = {
  schema = "molten.consensus.engine-production-policy.v2",
  policy_id = "synthetic-three-host-lan-policy",
  algorithm_profile = "raft",
  profile_version = "live-raft-static-v1",
  implementation_id = "live-raft-static-v1",
  environment = "synthetic-three-host-lan",
  failure_model_ref = SyntheticRef,
  source_binding_ref = SyntheticBinding,
  evidence = std.record.from_array (std.array.map Bind Contracts.EvidenceClasses),
  rollback_posture = "rollback-supported",
}
in
{
  policy = Policy,
  registration = (Registration & { environment_policies | force = [Policy] }) | Contracts.Registration,
}
