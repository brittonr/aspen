# Consensus deltas

## ADDED Requirements

### Requirement: The live fault profile admits a single-member disk loss
r[molten.consensus.live_disk_loss_fault] Molten MUST admit a `disk-loss` fault profile naming exactly one cohort endpoint and a `down_ms` within the generic 120 000 ms bounds and the heal deadline, and MUST refuse one naming an unknown endpoint, several endpoints, a disruption longer than its heal deadline, a heal deadline beyond the generic bound, or any extra field. The Nickel `DiskLoss` contract and the campaign config admission MUST refuse the same selections.

#### Scenario: A disk loss of one member is admitted
- GIVEN a disk-loss selection naming one cohort endpoint within the generic bounds
- WHEN campaign admission runs
- THEN it is admitted, and a malformed or out-of-bound one is refused before any effect.

### Requirement: An unchallenged probe reports the process's rebuild
r[molten.consensus.reliability_probe_rebuild] A reliability host MUST answer an unchallenged probe with `rebuild = rebuilding` while its replica rebuilds lost Raft state, and `rebuild = rebuilt` for the rest of a process that has rebuilt; a process that never rebuilt MUST answer no `rebuild`. A challenged probe MUST carry none. The answer is advisory and unsigned.

#### Scenario: A rebuilt process keeps reporting it
- GIVEN a process that started rebuilding
- WHEN it is admitted as a voter again
- THEN its later unchallenged probes report `rebuilt`, and a challenged probe reports nothing.

### Requirement: Production admission requires single-member disk-loss evidence
r[molten.fabric_consistency.production_disk_loss_evidence] The production evidence classes MUST include `single-member-disk-loss` in both the Nickel registration contract and the coordination-core kernel, so a policy that binds no accepted ref for it is denied and an evidence bundle of that class is accepted. An environment declaration MUST describe `single-member-disk-loss` in its failure model, MUST place `multi-member-disk-loss` out of model, and MUST NOT place any failure class it describes, nor the unqualified `disk-loss`, out of model.

#### Scenario: A policy without disk-loss evidence is denied
- GIVEN a policy binding every other evidence class
- WHEN production admission decides
- THEN it denies, naming `single-member-disk-loss`.

#### Scenario: A declaration that keeps disk loss out of model is refused
- GIVEN a declaration without the single-member class, without `multi-member-disk-loss` out of model, or with `disk-loss` out of model
- WHEN the contract checks it
- THEN it is refused.
