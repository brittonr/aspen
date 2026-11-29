# The live Raft engine's production-admission registration. `environments/` declares the target
# environment, but no environment policy is registered here until the operator approves it, and no
# signed operator approval exists, so every production-admission decision denies.
let Contracts = import "contracts.ncl" in
{
  schema = "molten.consensus.production-admission-registration.v1",
  algorithm_profile = "raft",
  profile_version = "live-raft-static-v1",
  implementation_id = "live-raft-static-v1",
  production_status = "policy-gated-denied-production",
  default_decision = "deny",
  evidence_classes = Contracts.EvidenceClasses,
  environment_policies = [],
  non_claims = [
    "no-registered-environment-policy",
    "no-operator-approval-receipt",
    "loopback-distinct-process-evidence-is-not-environment-evidence",
    "policy-without-approval-never-admits",
  ],
} | Contracts.Registration
