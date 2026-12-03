# Consensus deltas

## ADDED Requirements

### Requirement: Each production evidence class admits named campaign run kinds
r[molten.fabric_consistency.production_evidence_classes] Molten MUST keep one table that maps every production evidence class to the campaign run kinds that evidence it, and every class MUST admit at least one kind a live cohort campaign produces. A workload run's kind MUST be its fault mechanism, with a snapshot catch-up restart a kind of its own; a stale-epoch replay, membership-probe, resource-soak or operator-recovery run's kind MUST be its scenario. Evidence bundle assembly and verification MUST refuse a run, however valid, whose kind its bundle's class does not admit.

#### Scenario: A run evidences only the classes that admit its kind
- GIVEN a bounded-valid process-restart run and a bounded-valid disk-loss run
- WHEN each is bundled for `crash-and-restart` and for `durable-recovery`
- THEN the process restart is admitted only for `crash-and-restart`, and the disk loss for neither.

### Requirement: An evidence bundle re-judges the content of every run
r[molten.fabric_consistency.production_evidence_content] Evidence bundle assembly and verification MUST re-judge every run from its retained artifacts and MUST refuse a run whose content does not prove a bounded-valid campaign. Every artifact MUST lie inside its run's directory, and every run MUST hold its `bounded-live-valid` campaign summary. A workload run's retained `live-reliability/` tree and import inputs MUST re-run intake and import to `bounded-valid`; its rail profile MUST name the bundle entry's run and the bundle's environment, and every member's signed readiness proof MUST name the bundle's startup source binding. A stale-epoch replay, membership-probe or operator-recovery transcript MUST pass its validator over one static-voter cohort its own post-phase reads observed, and a resource soak's samples MUST re-evaluate under its declared bounds to exactly its retained report. A run that is only metadata, holds no summary, re-judges to anything else, or names another run, environment or binding MUST be refused with a diagnostic naming the failed check, and a tampered artifact MUST be refused by its digest. Operator tooling MUST apply the same checks to every bundle a policy binds.

Non-claim: a stale-epoch replay, membership-probe, operator-recovery or resource-soak run retains no signed statement of the environment or startup source binding it ran on. For such a run both rest on its campaign summary, which the bundle binds to its header; the bundle does not prove them, and such a run MUST still be admitted when its content re-judges. The gap closes only when these scenarios retain each member's signed readiness proof, as a workload run does.

#### Scenario: Re-judged runs assemble and verify
- GIVEN a retained workload run and a retained replay, membership-probe, runbook and soak run, each bounded-valid on the bundle's environment and binding
- WHEN each is bundled for a class that admits its kind and the bundle is verified, alone or against a policy
- THEN it is admitted with the same evidence ref.

#### Scenario: Metadata, a missing summary or failed content is refused
- GIVEN a run that is only its summary, a run without its summary, a workload run whose import does not hold, a transcript that does not validate, or a soak whose report its samples do not yield
- WHEN it is bundled, or a bundle naming it is verified alone or against a policy
- THEN it is refused, naming the missing or failed content.

#### Scenario: A workload run on another binding is refused
- GIVEN a workload run whose members signed readiness on another startup source binding, or whose rail names another environment or run
- WHEN it is bundled for the bundle's binding and environment
- THEN it is refused as `run-binding`, `run-environment` or `run-identity`.

#### Scenario: A non-workload run's binding rests on its summary
- GIVEN a bounded-valid replay, membership-probe, runbook or soak run whose summary names the bundle's environment and binding
- WHEN it is bundled for a class that admits its kind
- THEN it is admitted, and the bundle claims nothing about the binding beyond the summary.
