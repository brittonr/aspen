## Phase 1: Implementation

- [x] [serial] Add `UnicastBindAdmission`, `with_admitted_unicast_bind`, the shared unicast denials and listener/client `BindEvidence`; keep the default capability loopback-only and `with_unicast_bind` test-only. r[molten.fabric_transport.live_service_unicast_bind]
- [x] [serial] Carry the signed admission through `NodeInput.unicast_bind_ref` and `Transport.unicast_bind`, deny mismatched listener or client addresses, and admit live cohort members' non-loopback peer sockets. r[molten.consensus.live_service_unicast_bind]
- [x] [serial] Add positive bound-and-serve and negative deny-before-bind tests (unadmitted IP, mismatched port, wildcard, link-local, multicast, IPv4-mapped, scoped IPv6, port 0, second unicast IP, malformed reference, default capability with a non-loopback IP). r[molten.fabric_transport.live_service_unicast_bind]
- [x] [serial] Run the OnixOS live campaign with admitted unicast binds and record its outcome. r[molten.consensus.live_service_unicast_bind]

## Verification (2026-11-29)

- `cargo test -p molten --lib -- fabric_transport::cross_process live_reliability:: raft::live_process::guest`: 116 passed, including `admitted_unicast_bind_binds_serves_and_records_its_admission` and `unicast_admission_denies_every_unadmitted_bind_before_binding`.
- Workspace Clippy `-D warnings` clean; `cargo octet check` 0 findings; `scripts/no-std-kernel-plans.sh --check` exit 0; proposal, design and tasks gates and strict Cairn validate passed.
- OnixOS live campaign `20261129T100543Z`: all three coordination services bound their admitted `192.168.1.x:7400` unicast sockets and served the full workload. The checker verdict was `valid`. Its import is blocked by an OnixOS teardown-ordering defect recorded in `add-live-consensus-reliability-adapter`.
