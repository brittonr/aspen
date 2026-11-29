# Contract fixture only: a synthetic environment policy that satisfies the policy contract. It is
# not part of the registration and no operator approval exists for it, so it admits nothing.
let Contracts = import "../contracts.ncl" in
let Registration = import "../registration.ncl" in
let SyntheticRef = "blake3:1111111111111111111111111111111111111111111111111111111111111111" in
let Bind = fun class => { field = class, value = SyntheticRef } in
let Policy = {
  schema = "molten.consensus.engine-production-policy.v1",
  policy_id = "synthetic-three-host-lan-policy",
  algorithm_profile = "raft",
  profile_version = "live-raft-static-v1",
  implementation_id = "live-raft-static-v1",
  environment = "synthetic-three-host-lan",
  failure_model_ref = SyntheticRef,
  evidence = std.record.from_array (std.array.map Bind Contracts.EvidenceClasses),
  approval_window_seconds = 86400,
  rollback_posture = "rollback-supported",
}
in
{
  policy = Policy,
  registration = (Registration & { environment_policies | force = [Policy] }) | Contracts.Registration,
}
