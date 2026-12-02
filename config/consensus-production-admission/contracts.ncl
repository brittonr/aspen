# Typed authoring contracts for live Raft production admission. The registration declares the
# exact engine, its policy-gated status, and the environment policies an operator has declared.
# A committed policy alone admits, for its declared environment and only on nodes running the
# startup source binding it names (`source_binding_ref`, the BLAKE3 of the runtime binding's
# `binding.json`, the same value its evidence bundles carry as `binding_ref`).
let Prelude = import "../../docs/nickel-contract-prelude.ncl" in
let RequiredEvidenceClasses = [
  "separate-process-identity",
  "separate-durable-namespaces",
  "admitted-live-transport",
  "quorum-formation-and-loss",
  "elections",
  "commit",
  "read-currentness",
  "crash-and-restart",
  "durable-recovery",
  "single-member-disk-loss",
  "snapshot-catch-up",
  "stale-epoch-fencing",
  "placement-and-membership",
  "bounded-resources",
  "operator-recovery",
]
in
let AlgorithmProfile = "raft" in
let LiveRaftVersion = "live-raft-static-v1" in
let LiveRaftImplementation = "live-raft-static-v1" in
let ReservedEnvironments = ["model", "production"] in
let Exact = fun expected => Prelude.contract (Prelude.is_exact_string expected) in
let DeclaredEnvironment =
  Prelude.contract (fun value =>
    Prelude.is_stable_id value && !(std.array.elem value ReservedEnvironments)
  )
in
let Evidence = {
  separate-process-identity | Prelude.contracts.Blake3Ref,
  separate-durable-namespaces | Prelude.contracts.Blake3Ref,
  admitted-live-transport | Prelude.contracts.Blake3Ref,
  quorum-formation-and-loss | Prelude.contracts.Blake3Ref,
  elections | Prelude.contracts.Blake3Ref,
  commit | Prelude.contracts.Blake3Ref,
  read-currentness | Prelude.contracts.Blake3Ref,
  crash-and-restart | Prelude.contracts.Blake3Ref,
  durable-recovery | Prelude.contracts.Blake3Ref,
  single-member-disk-loss | Prelude.contracts.Blake3Ref,
  snapshot-catch-up | Prelude.contracts.Blake3Ref,
  stale-epoch-fencing | Prelude.contracts.Blake3Ref,
  placement-and-membership | Prelude.contracts.Blake3Ref,
  bounded-resources | Prelude.contracts.Blake3Ref,
  operator-recovery | Prelude.contracts.Blake3Ref,
}
in
let PolicyContract = {
  schema | Exact "molten.consensus.engine-production-policy.v2",
  policy_id | Prelude.contracts.StableId,
  algorithm_profile | Exact AlgorithmProfile,
  profile_version | Exact LiveRaftVersion,
  implementation_id | Exact LiveRaftImplementation,
  environment | DeclaredEnvironment,
  failure_model_ref | Prelude.contracts.Blake3Ref,
  source_binding_ref | Prelude.contracts.Blake3Ref,
  evidence | Evidence,
  rollback_posture | Prelude.contract (Prelude.is_one_of ["rollback-supported", "rollback-denied-with-review"]),
}
in
let RegistrationContract =
  std.contract.Sequence [
    {
      schema | Exact "molten.consensus.production-admission-registration.v1",
      algorithm_profile | Exact AlgorithmProfile,
      profile_version | Exact LiveRaftVersion,
      implementation_id | Exact LiveRaftImplementation,
      production_status | Exact "policy-gated-denied-production",
      default_decision | Exact "deny",
      evidence_classes | Prelude.contract (fun value => value == RequiredEvidenceClasses),
      environment_policies | Array PolicyContract,
      non_claims | Prelude.contracts.NonEmptyUniqueStringArray,
    },
    Prelude.contract (fun registration =>
      Prelude.distinct_by (fun policy => policy.environment) registration.environment_policies
      && Prelude.distinct_by (fun policy => policy.policy_id) registration.environment_policies
    )
  ]
in
{
  EvidenceClasses = RequiredEvidenceClasses,
  EnvironmentPolicy = PolicyContract,
  Registration = RegistrationContract,
  Environment = DeclaredEnvironment,
  Engine = {
    algorithm_profile = AlgorithmProfile,
    profile_version = LiveRaftVersion,
    implementation_id = LiveRaftImplementation,
  },
}
