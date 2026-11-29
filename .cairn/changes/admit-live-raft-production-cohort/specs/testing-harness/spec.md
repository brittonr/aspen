# Testing harness deltas

## ADDED Requirements

### Requirement: Cohort campaigns run in denial mode over admitted guest VMs
r[molten.testing.live_cohort_campaign] `molten reliability campaign` MUST admit a `molten.live-cohort-campaign.v1` selection before any effect. Admission MUST require all of the following:

- denial mode;
- a declared non-reserved environment and an exact 40-hex Aspen revision;
- 3 or 5 distinct guest members whose public endpoints are bound to their own peer addresses and equal the signed workload's endpoints;
- each member's Cloud Hypervisor VM unit on its physical host;
- closed character sets for every token rendered into a root ssh script.

The driver MUST refuse to start while any member holds a residual `inet molten-fault` table or an inactive unit. Its fault mechanisms MUST touch only the guests' Molten units, the guests' own `inet molten-fault` table, and the guests' VM units:

- in-guest SIGKILL, with a stop for the hold;
- a strict-majority stop;
- an in-guest partition;
- a guest reboot;
- VM power loss on the physical host.

It MUST retain the semantic history v2, the effect record, the readiness observations and an `effects.jsonl` provider log in the shapes `molten reliability intake` reads, and it MUST state every shortfall rather than classify the run as bounded-live-valid. Snapshot catch-up MUST be refused unless one member is down and the plan holds more fault-phase writes than the snapshot threshold.

The replay, membership-probe, runbook and soak phases MUST each be admitted only as follows:

- **Replay:** a captured signed write is denied verbatim before any effect after failover and after restart, and a re-signed retry commits in a later term.
- **Membership probes:** every required probe kind is denied with its expected diagnostic.
- **Runbook:** every required step succeeds.
- **All three:** the cohort serves on every endpoint afterwards.
- **Soak:** finite unit limits, full coverage and no restart.

A dry run MUST contact no host, MUST say `mode = "dry-run"` in its summary, and MUST NOT be accepted by `molten.production-evidence-bundle.v1`, whose `evidence.<class>` ref is the BLAKE3 of the canonical bundle.

#### Scenario: Every fault kind imports through the dry-run cohort
- GIVEN an admitted workload campaign for no fault, a partition, a process restart, a majority stop, a VM reboot or a VM power loss
- WHEN the driver runs it against the in-memory guest cohort with independently signed readiness probes
- THEN `intake` and `import` admit the retained campaign as bounded-valid evidence
- AND the provider log names each guest or VM-host action it took.

#### Scenario: Unsafe starts and unobserved faults are refused
- GIVEN a residual fault table, an inactive unit, a fault the targets never showed, or missing readiness
- WHEN the campaign runs
- THEN it refuses before any effect, or it states the shortfall and intake refuses the campaign.

#### Scenario: Phase transcripts are admitted only when every check holds
- GIVEN a replay, membership-probe or runbook transcript
- WHEN a replay was accepted or re-signed, a probe was admitted or denied for another reason, or a runbook action failed
- THEN the transcript is refused.
