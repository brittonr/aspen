# Testing harness deltas

## ADDED Requirements

### Requirement: Boot-cycle faults re-admit the target's readiness
r[molten.testing.live_cohort_boot_cycle_readiness] After a `vm-reboot` or `vm-power-loss` the cohort campaign driver MUST read the target's readiness admission again before it verifies readiness, and MUST verify each member's readiness against its post-recovery admission. Each retained `readiness/<node>.json` MUST be a `molten.live-readiness-observation.v2` that states the `setup_admission` and the post-recovery `admission`. `molten reliability intake` MUST accept only that shape. It MUST refuse an observation whose post-recovery admission differs from its setup admission in the probe key, group, membership, generation, transport session or readiness, and MUST refuse a changed grant or bootstrap on any member other than the one the operator-selected fault restarts with a new boot.

#### Scenario: A rebooted member's fresh grant imports
- GIVEN a dry-run VM reboot whose target's authority unit issues a fresh grant at boot
- WHEN the driver re-reads its admission after recovery and verifies readiness against it
- THEN the retained observation states both grants and the campaign imports as bounded-valid.

#### Scenario: Changes beyond the fresh grant are refused
- GIVEN a v2 observation whose post-recovery admission changed group, membership or generation, or a fresh grant on a member no boot-cycle fault restarted
- WHEN intake converts the campaign
- THEN it refuses with `Recovery`.

#### Scenario: A v1 observation is refused
- GIVEN a readiness observation in the v1 shape or labelled v1
- WHEN intake converts the campaign
- THEN it refuses the campaign.

### Requirement: Readiness waits for one agreed, known leader
r[molten.testing.live_cohort_leader_stability] The cohort campaign driver MUST count a stable-membership round only when every endpoint reports the same Raft term and the same leader, and that leader is a cohort member. Any term or leader change MUST restart the count. It MUST declare `ready` only after the admitted number of rounds spanning at least the fault's stable-membership span and at least one maximal election of the deployed cohort. The post-phase checks of the replay, membership-probe and runbook phases MUST use the same agreement.

#### Scenario: An agreed term without a leader is never ready
- GIVEN a dry-run cohort whose killed leader is never replaced
- WHEN every endpoint reports one term and no leader
- THEN the driver records no stable-membership round and no `ready`, and states `recovery-not-ready`.

#### Scenario: A leader change restarts the count
- GIVEN agreed rounds under one leader
- WHEN a round reports another leader or term
- THEN the count and its span restart from that round.

#### Scenario: One leader for the whole window becomes ready
- GIVEN a dry-run restart of the leader
- WHEN the cohort elects a leader and every endpoint names it for one maximal election
- THEN `ready` follows the election and the window, and the campaign imports.

### Requirement: Campaign operations retry within bounds
r[molten.testing.live_cohort_bounded_retries] The cohort campaign driver MUST retry an attempt denied before any effect, or a read that came back `info`, as the next attempt of the same logical operation bound to the attempt before it, within the process's wave slot. Retries MUST wait one probe interval and MUST end after the profile's attempt bound or once the recovery timeout has passed since the first attempt; an `info` read MUST be retried only while its endpoint names a leader that itself answers a probe. The driver MUST NOT retry a write that came back `info`. Final reads MUST retry the same way, and intake MUST build each endpoint's recovery row from the operation's last attempt, which MUST be `ok`. The register history audit MUST admit a retry that follows an `info` or a `fail` attempt and MUST refuse one that follows an acknowledged or pending attempt.

#### Scenario: An uncertain read answered on its third attempt
- GIVEN a dry-run read whose first two responses are lost
- WHEN the driver retries it
- THEN the history records three attempts linked by `retry_of_attempt` and validates, and the campaign imports.

#### Scenario: The attempt and time bounds hold
- GIVEN a read that keeps coming back `info`
- WHEN the attempt bound or the recovery timeout is reached
- THEN no further attempt is sent and the last outcome stands.

#### Scenario: Uncertain writes and reads of a down member are not retried
- GIVEN a write that came back `info`, or a read of a member that answers no probe
- WHEN the driver considers a retry
- THEN it sends none, while a write denied before any effect is retried.

#### Scenario: R2-shaped faults stay within the deployed uncertainty bound
- GIVEN the deployed workload profile with `max_uncertain = 16`, a dry-run cohort whose followers keep a lost leader for 3 s before a new one is elected, a `process-restart` of the leader and a two-member `majority-stop`
- WHEN the driver runs each campaign
- THEN no member that stayed up answers `info`, each history stays within `max_uncertain`, and each campaign imports as bounded-valid.
