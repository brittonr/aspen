let Faults = import "faults.ncl" in
# Authoring of `molten.live-cohort-campaign.v1` selections for `molten reliability campaign
# --config`, one per evidence run against the Cloud Hypervisor guest cohort. `deployment` carries
# every address and path: the guest subnets, the static routes the controller uses, the guests' and
# physical hosts' ssh targets and the VM unit names are configuration, never written here.
# Every selection is in denial mode; `molten reliability campaign` admits it again before any
# effect. `deployment.profile` must be the cohort's deployed workload (`campaign.ncl` `register`,
# or `snapshot_catch_up` for the catch-up run only).
fun deployment =>
  let endpoints = std.array.map (fun host => host.endpoint) deployment.hosts in
  let first = std.array.first deployment.hosts in
  # The member whose Raft namespace a disk loss deletes: `deployment.disk_loss_node` when the
  # deployment names one, else the first host. A name no host carries fails the selection's export.
  let lost_node = std.record.get_or "disk_loss_node" first.node deployment in
  let lost = std.array.first (std.array.filter (fun host => host.node == lost_node) deployment.hosts) in
  let majority = std.array.slice 0 (std.number.floor (std.array.length endpoints / 2) + 1) endpoints in
  let bounds = {
    heal_deadline_ms = 120000,
    recovery_deadline_ms = 60000,
    stable_membership_ms = 500,
    final_read_deadline_ms = 30000,
  }
  in
  # A guest reboot or power cycle outlasts the generic 120 s heal bound.
  let vm_bounds = {
    heal_deadline_ms = 600000,
    recovery_deadline_ms = 60000,
    stable_membership_ms = 500,
    final_read_deadline_ms = 30000,
  }
  in
  # The snapshot catch-up restart holds its member down for the whole fault phase, which the
  # workload drives (620 s at R5 for about 2,800 operations), so only its heal deadline reaches the
  # catch-up cap; recovery, stability and the final read keep the generic bounds.
  let catch_up_bounds = {
    heal_deadline_ms = 3600000,
    recovery_deadline_ms = 60000,
    stable_membership_ms = 500,
    final_read_deadline_ms = 30000,
  }
  in
  let campaign = fun name selected =>
    {
      schema = "molten.live-cohort-campaign.v1",
      run_id = "%{deployment.run_prefix}-%{name}",
      environment = deployment.environment,
      aspen_rev = deployment.aspen_rev,
      production_admission = "denied",
      cohort_run_id = deployment.cohort_run_id,
      controller_address = deployment.controller_address,
      source_binding_ref = deployment.source_binding_ref,
      build_ref = deployment.build_ref,
      product_executable = deployment.product_executable,
      molten = deployment.molten,
      client_key = deployment.client_key,
      peer_ports = deployment.peer_ports,
      profile = deployment.profile,
      hosts = deployment.hosts,
      checker_id = deployment.checker_id,
      checker = deployment.checker,
      identities = deployment.identities,
      timing = deployment.timing,
      scenario = selected,
    }
  in
  let workload = fun name selected => campaign name { kind = "workload", fault = selected } in
  let molten = deployment.molten in
  {
    no_fault = workload "no-fault" (Faults.no_fault endpoints bounds),
    temporary_partition =
      workload "temporary-partition"
        (Faults.temporary_partition endpoints bounds {
          left = std.array.slice 0 1 endpoints,
          right = std.array.slice 1 (std.array.length endpoints) endpoints,
          duration_ms = 5000,
        }),
    process_restart = workload "process-restart" (Faults.process_restart endpoints bounds { endpoint = first.endpoint, down_ms = 5000 }),
    majority_stop = workload "majority-stop" (Faults.majority_stop endpoints bounds { endpoints = majority, down_ms = 5000 }),
    vm_reboot = workload "vm-reboot" (Faults.vm_reboot endpoints vm_bounds { endpoint = first.endpoint, down_ms = 5000 }),
    vm_power_loss = workload "vm-power-loss" (Faults.vm_power_loss endpoints vm_bounds { endpoint = first.endpoint, down_ms = 5000 }),
    disk_loss = workload "disk-loss" (Faults.disk_loss endpoints bounds { endpoint = lost.endpoint, down_ms = 5000 }),
    snapshot_catch_up =
      workload "snapshot-catch-up"
        (Faults.snapshot_catch_up endpoints catch_up_bounds { endpoint = first.endpoint, down_ms = 5000 }),
    stale_epoch_replay = campaign "stale-epoch-replay" { kind = "stale-epoch-replay", member = first.node },
    membership_probes =
      campaign "membership-probes" {
        kind = "membership-probes",
        probes = [
          {
            id = "non-member-grant",
            kind = "non-member-grant",
            host = first.node,
            target = null,
            script = "d=$(mktemp -d) && %{molten} reliability live-authority --cohort %{deployment.cohort_file} --keys %{deployment.keys_dir} --node campaign-non-member --out \"$d/authority\"; s=$?; rm -rf \"$d\"; exit $s",
            expect = "cohort has no such member",
          },
          # onix-core's `molten-raft-cohort.json` is jq's pretty-printed output (`"name": "<member>"`),
          # so the rewrite tolerates any whitespace around the colon, and a rewrite that changed
          # nothing fails without the expected diagnostic. The substituted name is absent from the
          # public key manifest, so `live-authority` refuses the cohort in its admission check.
          {
            id = "substituted-membership",
            kind = "substituted-membership",
            host = first.node,
            target = null,
            script = "d=$(mktemp -d) && sed 's/\"name\"[[:space:]]*:[[:space:]]*\"%{deployment.member_name}\"/\"name\": \"campaign-substitute\"/' %{deployment.cohort_file} > \"$d/cohort.json\" && { grep -q '\"name\": \"campaign-substitute\"' \"$d/cohort.json\" || { echo 'membership substitution not applied' >&2; false; }; } && %{molten} reliability live-authority --cohort \"$d/cohort.json\" --keys %{deployment.keys_dir} --node campaign-substitute --out \"$d/authority\"; s=$?; rm -rf \"$d\"; exit $s",
            expect = "live cohort names, keys or grant lifetime are not admitted",
          },
          {
            id = "foreign-teardown",
            kind = "foreign-teardown",
            host = first.node,
            target = (std.array.at 1 deployment.hosts).node,
            script = null,
            expect = "teardown-outside-local-endpoint",
          },
        ],
      },
    resource_soak =
      campaign "resource-soak" {
        kind = "resource-soak",
        declared = {
          hosts = std.array.map (fun host => host.node) deployment.hosts,
          duration_ms = 86400000,
          interval_ms = 1000,
          max_gap_ms = 5000,
          redb_max_bytes = deployment.redb_max_bytes,
        },
        redb = deployment.redb_path,
      },
    operator_recovery =
      campaign "operator-recovery" {
        kind = "operator-recovery",
        steps = [
          {
            id = "cold-restart",
            kind = "cold-restart",
            actions = [
              { host = "all", script = "systemctl stop %{first.unit}" },
              { host = "all", script = "systemctl start %{first.unit}" },
            ],
          },
          {
            id = "grant-renewal",
            kind = "grant-renewal",
            actions = [{ host = "all", script = "systemctl start %{deployment.renew_unit}" }],
          },
          { id = "rollback", kind = "rollback", actions = [{ host = "all", script = deployment.rollback_script }] },
          { id = "roll-forward", kind = "roll-forward", actions = [{ host = "all", script = deployment.forward_script }] },
        ],
      },
  }
