# The live Raft engine's production-admission registration. No environment is declared and no
# operator approval exists, so every production-admission decision denies.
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
    "no-declared-production-environment",
    "no-operator-approval-receipt",
    "loopback-distinct-process-evidence-is-not-environment-evidence",
    "policy-without-approval-never-admits",
  ],
} | Contracts.Registration
