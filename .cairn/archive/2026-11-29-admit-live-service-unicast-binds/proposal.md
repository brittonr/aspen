## Why

The live consensus reliability campaign (`add-live-consensus-reliability-adapter`) runs three Molten nodes in separate VMs on OnixOS. In run `20261129T084845Z`, `molten reliability service serve` exited on every node with `initial cross-process Iroh profile requires an explicit loopback bind address`. The default cross-process Iroh profile admits only loopback binds. Its one unicast route, `EndpointCapability::with_unicast_bind`, is test-only and serves just the ChaosControl guest. The direct-LAN profile admits unicast binds, but the coordination service does not use it. A multi-host live service therefore cannot start.

## What Changes

- Add a typed `UnicastBindAdmission { bind_addr, admission_ref }` and `EndpointCapability::with_admitted_unicast_bind`. These are the only production route to one non-loopback listener bind: the exact admitted IP and port, plus client binds on that IP. The default capability stays loopback-only, and `with_unicast_bind` stays test-only.
- Reuse the existing unicast denials: unspecified, multicast, broadcast, link-local, scoped, IPv4-mapped and loopback IPs; port 0; a second unicast admission; a malformed admission reference.
- Record `BindEvidence { address, class, admission_ref }` on each `Listener` and `ClientEndpoint`. The class is `loopback`, `admitted-unicast` or `guest-unicast`.
- The live coordination service takes an optional signed `unicast_bind` in its transport configuration, derived from the deployment's `NodeInput.unicast_bind_ref`. Its listener and client addresses must match the admission. A live cohort member with a non-loopback peer socket is admitted under a run-scoped reference.
- EndpointId peer admission and `ip_hint_domain` export are unchanged.

## Impact

- **Files**: `src/fabric_transport/cross_process/iroh/parts/shell/{p000,p001,p004}/body.rs`, `src/fabric_transport/cross_process/parts/tests/p005/body.rs`, `src/reliability/service/{recipe.rs,recipe/network.rs,recipe/cohort.rs,setup/network.rs}`, and the NodeInput fixtures.
- **Testing**: focused transport and live-reliability library tests, Clippy, Octet, no-std plans, strict Cairn, and the OnixOS live campaign.
