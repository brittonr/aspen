## ADDED Requirements

### Requirement: Per-family native capability-qualification producers enforce environment, placement, and cross-family provenance
r[molten.capability_qualification.native_cross_host_producers] Aspen MUST provide dedicated native exact-build evidence producers in `crates/molten-harness` and `tools/capability-report.rs` mapped explicitly to every `nixos-vm` and `cross-host` family in `config/capability-report/capabilities.json` (`durable-restart-{nixos-vm,cross-host}`, `post-effect-uncertainty-{nixos-vm,cross-host}`, `frame-and-fencing-nixos-vm`, `remote-frame-cross-host`, `restore-current-admission-nixos-vm`, `quorum-loss-and-recovery-{nixos-vm,cross-host}`). Each producer MUST reuse the declaration-key, `selection.json` / `selection_ref`, digest, and bounded <=128 MiB content-reread verification machinery paired with its own family-specific content judge, MUST enforce exact startup `binding_ref` equality and row-matched execution environment (`onix-local-nixos-vm-dynamic-v1.ncl` may populate ONLY executed `*-nixos-vm` rows; `*-cross-host` rows require independent physical placement readback beyond guest endpoint signatures alone), MUST reject a valid Raft bundle offered for any unrelated capability row, and MUST leave unexecuted rows `not-recorded`.

#### Scenario: Dedicated VM and multi-host producers populate only their matching capabilities.json families
- GIVEN separate canonical bundles produced by the dedicated per-family producers on `onix-local-nixos-vm-dynamic-v1.ncl` (NixOS-VM) and `onix-home-lan-4vm-dynamic-v1.ncl` (distinct physical hosts with independent placement readback) running the exact candidate `binding_ref`
- WHEN `tools/capability-report.rs` evaluates each bundle
- THEN each producer populates only its own matching `*-nixos-vm` or `*-cross-host` family in `config/capability-report/capabilities.json` with reproducible digest readback while unexecuted rows remain `not-recorded`.

#### Scenario: Cross-family Raft substitution, same-host endpoints, self-supplied keys, wrong run kind, missing disk-loss, bare-metal-for-VM, or loopback denies fail-closed
- GIVEN planted evidence featuring a valid Raft bundle offered for `durable-restart-cross-host` or `remote-frame-cross-host`, two endpoints on one physical host lacking independent distinct-host placement readback, self-supplied keys absent from `--environment-declaration`, valid digest with wrong run kind, VM reboot substituted for `single-member-disk-loss`, bare-metal evidence offered for a `*-nixos-vm` row, loopback observations, or mismatched `binding_ref`
- WHEN the per-family qualification producers validate each case
- THEN every planted case denies fail-closed with an exact diagnostic and populates zero qualification rows.
