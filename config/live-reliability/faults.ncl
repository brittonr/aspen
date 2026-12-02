let Contracts = import "contracts.ncl" in
# Select one profile against the exact register endpoints. This does not grant a
# provider permission or supply an effect reference for a disruptive run.
{
  no_fault = fun endpoints bounds =>
    (bounds & { fault = { kind = "no-fault" } }) | Contracts.NoFault endpoints,
  process_restart = fun endpoints bounds restart =>
    (bounds & { fault = restart & { kind = "process-restart" } }) | Contracts.ProcessRestart endpoints,
  # The snapshot catch-up restart: its member stays down for the whole fault phase.
  snapshot_catch_up = fun endpoints bounds restart =>
    (bounds & { fault = restart & { kind = "process-restart", snapshot_catch_up = true } })
    | Contracts.SnapshotCatchUp endpoints,
  temporary_partition = fun endpoints bounds partition =>
    (bounds & { fault = partition & { kind = "temporary-partition" } }) | Contracts.TemporaryPartition endpoints,
  majority_stop = fun endpoints bounds stop =>
    (bounds & { fault = stop & { kind = "majority-stop" } }) | Contracts.MajorityStop endpoints,
  vm_reboot = fun endpoints bounds reboot =>
    (bounds & { fault = reboot & { kind = "vm-reboot" } }) | Contracts.VmReboot endpoints,
  vm_power_loss = fun endpoints bounds outage =>
    (bounds & { fault = outage & { kind = "vm-power-loss" } }) | Contracts.VmPowerLoss endpoints,
  # One member's Raft namespace deleted while it is stopped; it rebuilds after the start.
  disk_loss = fun endpoints bounds loss =>
    (bounds & { fault = loss & { kind = "disk-loss" } }) | Contracts.DiskLoss endpoints,
}
