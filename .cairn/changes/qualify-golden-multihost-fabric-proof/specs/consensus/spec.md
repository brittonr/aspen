## ADDED Requirements

### Requirement: Versioned dynamic declaration and verifier qualify live-raft-dynamic-v1 disjointly from static H1
r[molten.consensus.multihost_dynamic_raft_qualification] Aspen MUST define a separate versioned dynamic environment declaration schema and parser (`dynamic-environment-declaration.v1`, `config/consensus-production-admission/dynamic-declaration.ncl` — leaving static `declaration.ncl` `[3, 5]` allowlist and preserved post-C5 static CLI commands `molten reliability {evidence-bundle, verify-evidence-bundle, verify-policy-evidence}` untouched), dedicated dynamic class IDs, admissible dynamic run kinds, and independent content judges (`molten-harness dynamic-evidence-bundle` / `verify-dynamic-evidence-bundle`, reusing the declaration-key, `selection.json`, digest, and bounded <=128 MiB reread verification library machinery). The multi-host dynamic campaign (`onix-home-lan-4vm-dynamic-v1.ncl`, declaring four voters' identities, distinct physical host placements, fault domains, member `probe_public_key`s, and `controller_client_public_key`) MUST execute `3 → 4 → 3` single-server reconfiguration under network partition, `SIGKILL`, VM reboot, and mandatory `single-member-disk-loss` (distinct from reboot), and verification MUST deny both directions of static↔dynamic substitution fail-closed (proving `molten reliability verify-policy-evidence` parses and rejects dynamic bundles at the verifier boundary).

#### Scenario: Valid four-member dynamic bundle passes versioned dynamic verification
- GIVEN the declared four-member `onix-home-lan-4vm-dynamic-v1.ncl` cohort running `live-raft-dynamic-v1` on the event-driven node daemon
- WHEN the Lattice campaign adds voter 4, injects partition, `SIGKILL`, VM reboot, and `single-member-disk-loss` faults, removes voter 1 under active writes, and runs `molten-harness verify-dynamic-evidence-bundle`
- THEN every committed write remains linearizable and durable with zero safety violations, disk-loss rebuild completes cleanly, and the valid dynamic bundle passes under its own dynamic evidence class.

#### Scenario: Static-to-dynamic and dynamic-to-static substitutions and incomplete fault runs deny fail-closed
- GIVEN a passing `live-raft-dynamic-v1` bundle offered to static `verify-policy-evidence`, a passing `live-raft-static-v1` bundle offered to `verify-dynamic-evidence-bundle`, or a dynamic run missing `single-member-disk-loss` or exhibiting a stale read/soak gap
- WHEN verification runs
- THEN both directions of static↔dynamic substitution deny fail-closed and incomplete/faulty dynamic runs are classified non-passing.
