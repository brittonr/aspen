let mk = import "profile.ncl" in
let Faults = import "faults.ncl" in
# Campaign workload selection. The disposable OnixOS rail
# (legacyPackages.x86_64-linux.moltenLiveReliability) reads `register` and `fault`; the real-host
# cohort deploys exactly one of `register` (default) or `snapshot_catch_up` as its signed workload.
# `inputs.identities` are the measured product identities and `inputs.endpoints` the cohort public
# endpoints in member order. The first member is partitioned from the other two; the partition
# hold equals `duration_ms`. Selecting this profile supplies no effect reference and no provider
# permission.
fun inputs =>
  let product = mk inputs.identities inputs.endpoints in
  # The OnixOS rail logs `heal` only after the fault-phase operation waves (it does not enforce
  # `phases.fault_ticks`), so apply-to-heal spans the 5 s hold plus those waves (21 operations in at
  # least 11 waves of at most 15 s each). 120 s is the authoring contract's maximum fault bound.
  let bounds = {
    heal_deadline_ms = 120000,
    recovery_deadline_ms = 60000,
    stable_membership_ms = 500,
    final_read_deadline_ms = 30000,
  }
  in
  {
    register = product,
    snapshot_catch_up = (import "catch-up.ncl") inputs.identities inputs.endpoints,
    fault =
      Faults.temporary_partition
        inputs.endpoints
        bounds
        {
          left = std.array.slice 0 1 inputs.endpoints,
          right = std.array.slice 1 3 inputs.endpoints,
          duration_ms = 5000,
        },
  }
