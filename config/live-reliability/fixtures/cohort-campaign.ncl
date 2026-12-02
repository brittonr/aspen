let mk = import "../profile.ncl" in
# Synthetic deployment for authoring checks only: three Cloud Hypervisor guests on per-host routed
# subnets. The references are placeholders that exercise the shapes, not artifact admission.
let ref = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" in
let guests = [
  { address = "172.16.0.10", physical = "britton-desktop", host_address = "192.168.1.252" },
  { address = "172.16.1.10", physical = "aspen1", host_address = "192.168.1.239" },
  { address = "172.16.2.10", physical = "aspen3", host_address = "192.168.1.132" },
]
in
let endpoints = std.array.map (fun guest => "%{guest.address}:7500") guests in
let product_identities = { generator_ref = ref, adapter_ref = ref, model_ref = ref, outcome_ref = ref } in
let deployment = {
  run_prefix = "fixture",
  environment = "onix-home-lan-3vm-v1",
  aspen_rev = "0000000000000000000000000000000000000000",
  cohort_run_id = "molten-raft-cohort-onix-home-lan-3vm-v1",
  controller_address = "192.168.1.252",
  source_binding_ref = ref,
  build_ref = "/nix/store/molten-startup-source-binding",
  product_executable = ref,
  molten = "/run/current-system/sw/bin/molten",
  client_key = "/run/molten-controller/client.key",
  peer_ports = [7400, 7600],
  profile = mk product_identities endpoints,
  hosts =
    std.array.map
      (fun guest =>
        {
          node = "node:%{guest.physical}",
          ssh = "root@%{guest.address}",
          peer_address = guest.address,
          endpoint = "%{guest.address}:7500",
          unit = "molten-coordination.service",
          service_user = "molten",
          state_root = "/var/lib/molten",
          authority_root = "/run/molten-controller/authority/%{guest.physical}",
          readiness_admission = "/run/molten-artifacts/authority/readiness-admission.json",
          vm = {
            host = guest.physical,
            ssh = "root@%{guest.host_address}",
            unit = "cloud-hypervisor-molten-%{guest.physical}.service",
          },
        }
      )
      guests,
  checker_id = "chaoscontrol-native",
  checker = {
    executable = "/nix/store/semantic-history-contract/bin/semantic-history-contract",
    executable_blake3 = ref,
    checker_ref = ref,
    timeout_ms = 20000,
    max_bytes = 16777216,
  },
  identities = {
    molten-build = ref,
    deployment = ref,
    onixos-native-service = ref,
    service-profile = ref,
    artifact = ref,
  },
  timing = { request_deadline_ms = 10000, probe_interval_ms = 250, reboot_return_ms = 600000 },
  cohort_file = "/run/molten-cohort/cohort.json",
  keys_dir = "/run/molten-cohort/keys",
  member_name = "britton-desktop",
  renew_unit = "molten-coordination-renew.service",
  rollback_script = "nix-env -p /nix/var/nix/profiles/system --rollback && /nix/var/nix/profiles/system/bin/switch-to-configuration switch",
  forward_script = "nix-env -p /nix/var/nix/profiles/system --switch-generation 2 && /nix/var/nix/profiles/system/bin/switch-to-configuration switch",
  redb_path = "/var/lib/molten/coordination/registry.redb",
  redb_max_bytes = 1073741824,
  # The disk loss targets the second guest, not the first host it would default to.
  disk_loss_node = "node:aspen1",
}
in
(import "../cohort-campaign.ncl") deployment
