let Contracts = import "contracts.ncl" in
# Long, write-heavy register workload for the snapshot-catch-up evidence class. With seed 41 the
# 2813 fault-phase operations hold 2619 writes, more than the live recipe's snapshot threshold of
# 2048 entries (`RELIABILITY_SNAPSHOT_THRESHOLD_ENTRIES`), so a member stopped for the fault waves
# must be sent a snapshot on restart. `molten reliability campaign` re-checks the count for the
# generated plan before any effect. The member stays down for all 2813 operations (620 s at R5), so
# the cohort selection (`cohort-campaign.ncl` `snapshot_catch_up`) pairs this workload with the
# catch-up restart, whose heal deadline (`Contracts.SnapshotCatchUp`) covers that outage. Call with
# the measured identities and the cohort's public endpoints in member order; the cohort deploys
# exactly one workload at a time.
fun identities cohort_endpoints =>
{
  schema = "molten.live-register-profile.v1",
  group = "live-register-group",
  service = "service-registry",
  keys = ["live-register"],
  initial_value = null,
  values = [1, 2, 3, 4, 5, 6, 7, 8],
  generator_ref = identities.generator_ref,
  adapter_ref = identities.adapter_ref,
  model_ref = identities.model_ref,
  outcome_ref = identities.outcome_ref,
  seed = 41,
  read_weight = 1,
  write_weight = 15,
  clients = ["client-a", "client-b", "client-c", "client-d"],
  endpoints = cohort_endpoints,
  concurrency = 4,
  operations = 3072,
  control_operations = 256,
  consistency_model = "register",
  recovery = {
    timeout_ms = 60000,
    stable_membership_observations = 3,
    require_all_endpoint_reads = true,
  },
  evidence = {
    max_attempts_per_operation = 1,
    max_events = 8192,
    max_uncertain = 512,
    max_bytes = 16777216,
    checker_states = 1000000,
    checker_branches = 10000000,
    checker_memo_bytes = 134217728,
    checker_reductions = 1000000,
  },
} | Contracts.Profile
