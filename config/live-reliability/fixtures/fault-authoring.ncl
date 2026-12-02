let mk = import "../profile.ncl" in
let Faults = import "../faults.ncl" in
let Contracts = import "../contracts.ncl" in
# Synthetic references exercise authoring, not artifact or provider admission.
let ref = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" in
let product = mk { generator_ref = ref, adapter_ref = ref, model_ref = ref, outcome_ref = ref }
  ["node-a:7180", "node-b:7180", "node-c:7180"] in
let nodes = product.endpoints in
let bounds = {
  heal_deadline_ms = 10,
  recovery_deadline_ms = 100,
  stable_membership_ms = 10,
  final_read_deadline_ms = 10,
} in
let minority = ["node-a:7180"] in
let majority = ["node-b:7180", "node-c:7180"] in
# Generic bounds with one selected heal deadline.
let healing = fun heal => {
  heal_deadline_ms = heal,
  recovery_deadline_ms = 100,
  stable_membership_ms = 10,
  final_read_deadline_ms = 10,
} in
{
  accepted = {
    register = product,
    no_fault = Faults.no_fault nodes bounds,
    process_restart = Faults.process_restart nodes bounds {
      endpoint = "node-a:7180",
      down_ms = bounds.heal_deadline_ms,
    },
    temporary_partition = Faults.temporary_partition nodes bounds {
      left = minority,
      right = majority,
      duration_ms = bounds.heal_deadline_ms,
    },
    majority_stop = Faults.majority_stop nodes bounds {
      endpoints = majority,
      down_ms = bounds.heal_deadline_ms,
    },
    vm_reboot = Faults.vm_reboot nodes (healing 300000) {
      endpoint = "node-b:7180",
      down_ms = 240000,
    },
    vm_power_loss = Faults.vm_power_loss nodes (healing 300000) {
      endpoint = "node-c:7180",
      down_ms = 240000,
    },
    snapshot_catch_up = Faults.snapshot_catch_up nodes (healing 3600000) {
      endpoint = "node-a:7180",
      down_ms = 5000,
    },
    disk_loss = Faults.disk_loss nodes bounds {
      endpoint = "node-b:7180",
      down_ms = bounds.heal_deadline_ms,
    },
  },
  denied = {
    restart_over_heal = Faults.process_restart nodes bounds { endpoint = "node-a:7180", down_ms = 11 },
    partition_over_heal = Faults.temporary_partition nodes bounds {
      left = minority, right = majority, duration_ms = 11,
    },
    restart_outside_cohort = Faults.process_restart nodes bounds { endpoint = "other:7180", down_ms = 1 },
    partition_overlap = Faults.temporary_partition nodes bounds {
      left = minority, right = ["node-a:7180", "node-c:7180"], duration_ms = 1,
    },
    partition_incomplete = Faults.temporary_partition nodes bounds {
      left = minority, right = ["node-b:7180"], duration_ms = 1,
    },
    short_recovery = Faults.no_fault nodes {
      heal_deadline_ms = 10, recovery_deadline_ms = 9, stable_membership_ms = 10, final_read_deadline_ms = 10,
    },
    unsupported = (bounds & { fault = { kind = "durability" } }) | Contracts.NoFault nodes,
    supplied_effect = Faults.process_restart nodes bounds {
      endpoint = "node-a:7180", down_ms = 1, effect_ref = ref,
    },
    majority_stop_all = Faults.majority_stop nodes bounds { endpoints = nodes, down_ms = 1 },
    majority_stop_minority = Faults.majority_stop nodes bounds { endpoints = minority, down_ms = 1 },
    majority_stop_outside_cohort = Faults.majority_stop nodes bounds {
      endpoints = ["node-a:7180", "other:7180"], down_ms = 1,
    },
    majority_stop_over_heal = Faults.majority_stop nodes (healing 120001) { endpoints = majority, down_ms = 1 },
    vm_reboot_over_heal = Faults.vm_reboot nodes (healing 600001) { endpoint = "node-b:7180", down_ms = 1 },
    vm_power_loss_over_heal = Faults.vm_power_loss nodes (healing 600001) { endpoint = "node-c:7180", down_ms = 1 },
    restart_catch_up_heal = Faults.process_restart nodes (healing 3600000) { endpoint = "node-a:7180", down_ms = 1 },
    restart_catch_up_mark = Faults.process_restart nodes bounds {
      endpoint = "node-a:7180", down_ms = 1, snapshot_catch_up = true,
    },
    catch_up_over_heal = Faults.snapshot_catch_up nodes (healing 3600001) { endpoint = "node-a:7180", down_ms = 1 },
    catch_up_unmarked = (healing 3600000 & {
      fault = { kind = "process-restart", endpoint = "node-a:7180", down_ms = 1, snapshot_catch_up = false },
    }) | Contracts.SnapshotCatchUp nodes,
    catch_up_long_recovery = Faults.snapshot_catch_up nodes {
      heal_deadline_ms = 3600000, recovery_deadline_ms = 120001, stable_membership_ms = 10, final_read_deadline_ms = 10,
    } { endpoint = "node-a:7180", down_ms = 1 },
    catch_up_outside_cohort = Faults.snapshot_catch_up nodes (healing 3600000) { endpoint = "other:7180", down_ms = 1 },
    catch_up_over_down = Faults.snapshot_catch_up nodes (healing 5000) { endpoint = "node-a:7180", down_ms = 5001 },
    catch_up_long_down = Faults.snapshot_catch_up nodes (healing 3600000) { endpoint = "node-a:7180", down_ms = 120001 },
    disk_loss_over_heal = Faults.disk_loss nodes bounds { endpoint = "node-b:7180", down_ms = 11 },
    disk_loss_outside_cohort = Faults.disk_loss nodes bounds { endpoint = "other:7180", down_ms = 1 },
    disk_loss_reboot_heal = Faults.disk_loss nodes (healing 120001) { endpoint = "node-b:7180", down_ms = 1 },
    disk_loss_several_members = Faults.disk_loss nodes bounds { endpoints = majority, down_ms = 1 },
    disk_loss_catch_up_mark = Faults.disk_loss nodes bounds {
      endpoint = "node-b:7180", down_ms = 1, snapshot_catch_up = true,
    },
  },
}
