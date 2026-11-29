let mk = import "profile.ncl" in
let Faults = import "faults.ncl" in
# Disposable OnixOS campaign selection (legacyPackages.x86_64-linux.moltenLiveReliability).
# `inputs.identities` are the measured product identities and `inputs.endpoints` the three cohort
# public endpoints in member order. The first member is partitioned from the other two; the
# partition hold equals `duration_ms`. Selecting this profile supplies no effect reference and no
# provider permission.
fun inputs =>
  let product = mk inputs.identities inputs.endpoints in
  # The OnixOS rail emits `heal` after the fault-phase workload, so apply-to-heal spans the 5 s hold
  # plus the fault waves; the bound is the rail's own fault phase (`phases.fault_ticks`, 120 s).
  let bounds = {
    heal_deadline_ms = 120000,
    recovery_deadline_ms = 60000,
    stable_membership_ms = 500,
    final_read_deadline_ms = 30000,
  }
  in
  {
    register = product,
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
