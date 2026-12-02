# The live Raft engine's production-admission registration. `environments/` declares the target
# environment. A committed environment policy here admits production on its own, for its environment
# and only on nodes whose startup source binding is the one it names; until one is authored, every
# production-admission decision denies. This file is the one source file the startup source binding
# does not cover (`flake.nix` `startupBindingSource`), so a commit that authors a policy naming a
# binding leaves that binding unchanged.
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
    "loopback-distinct-process-evidence-is-not-environment-evidence",
    "policy-admits-only-its-named-startup-source-binding",
  ],
} | Contracts.Registration
