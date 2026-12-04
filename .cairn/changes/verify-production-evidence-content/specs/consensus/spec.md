# Consensus deltas

## ADDED Requirements

### Requirement: Each production evidence class admits named campaign run kinds
r[molten.fabric_consistency.production_evidence_classes] Molten MUST keep one table that maps every production evidence class to the campaign run kinds that evidence it, and every class MUST admit at least one kind a live cohort campaign produces. A workload run's kind MUST be its fault mechanism, with a snapshot catch-up restart a kind of its own; a stale-epoch replay, membership-probe, resource-soak or operator-recovery run's kind MUST be its scenario. A class MUST NOT admit a kind that does not exercise what it names: `separate-durable-namespaces` MUST NOT admit a no-fault run. Evidence bundle assembly and verification MUST refuse a run, however valid, whose kind its bundle's class does not admit.

#### Scenario: A run evidences only the classes that admit its kind
- GIVEN a bounded-valid process-restart run, a bounded-valid disk-loss run and a bounded-valid no-fault run
- WHEN each is bundled for `crash-and-restart`, `durable-recovery` and `separate-durable-namespaces`
- THEN the process restart is admitted only for `crash-and-restart`, and the disk loss and the no-fault run for none of them.

### Requirement: Production evidence is authenticated against the environment declaration's keys
r[molten.fabric_consistency.production_evidence_keys] The environment declaration a production policy binds as its failure model MUST name each member's readiness probe public key and the campaign controller's client public key, each a canonical Ed25519 public key, the probe keys distinct and none the client key; a declaration without them MUST NOT load. Evidence bundle assembly and verification MUST take the declaration, MUST refuse a bundle for another environment, and MUST verify every member's signed readiness proof under that member's declared probe key against the challenge the bundle expects of it (its declared node id and endpoint and the bundle's startup source binding), and every signed request a replay retains under the declared client key, never under a key the bundle carries. Checking the bundles a policy binds MUST refuse a declaration whose ref is not the policy's failure model.

#### Scenario: A proof under a key the declaration does not name is refused
- GIVEN a workload run whose member's readiness proof is re-signed, self-consistently, by another key or for another node id, or a replay whose requests are signed by another key, carry a malformed signature or name another cohort run
- WHEN it is bundled against the declaration
- THEN it is refused as `run-readiness` or `run-request-signature`, and the same run is refused against a declaration naming another key for that member or controller.

#### Scenario: A policy's evidence is judged against its own declaration
- GIVEN bundles verified against a declaration whose ref is not the policy's failure model
- WHEN the bundles the policy binds are checked
- THEN the check fails with a diagnostic naming both refs.

### Requirement: An evidence bundle re-judges the content of every run
r[molten.fabric_consistency.production_evidence_content] Evidence bundle assembly and verification MUST re-judge every run from its retained artifacts and MUST refuse a run whose content does not prove a bounded-valid campaign. Every artifact MUST lie inside its run's directory, and every run MUST hold its `bounded-live-valid` campaign summary and the campaign selection whose digest the summary names; the selection MUST admit, select the bundle entry's run, environment, startup source binding and revision, and serve exactly the declared members at their declared endpoints. A run's scenario family MUST be its selection's, its summary MUST state that family, and a run MUST NOT retain another family's artifacts. A workload run's retained `live-reliability/` tree and import inputs MUST re-run intake and import to `bounded-valid` under its selected fault, and its rail profile MUST name the bundle entry's run and the bundle's environment. A stale-epoch replay transcript MUST name its selected member, its final reads MUST cover exactly the distinct endpoints its steps addressed, and every recorded response MUST answer its request; a membership-probe transcript MUST hold exactly its selected probes; an operator-recovery transcript MUST record exactly its selected steps with each step's actions run on every host they name; each MUST pass its validator over the declared endpoints. A resource soak MUST declare exactly its selected bounds, and its samples MUST re-evaluate under them to exactly its retained report. Bundle verification MUST digest every artifact before judging any run, MUST then judge one run at a time from only the files its judge needs, each re-read and matched to its digest, and MUST refuse a run whose judged files exceed a bounded size. A run that is only metadata, holds no summary or selection, re-judges to anything else, or names another run, environment or binding MUST be refused with a diagnostic naming the failed check, and a tampered artifact MUST be refused by its digest. Operator tooling MUST apply the same checks to every bundle a policy binds.

Non-claim: a stale-epoch replay, membership-probe, operator-recovery or resource-soak run retains no member's signed statement of the environment or startup source binding it ran on. For such a run both rest on its campaign summary and the selection it binds; the bundle does not prove them, and such a run MUST still be admitted when its content re-judges. A replay's responses are unsigned: its outcomes are the controller's record, bound to the signed requests they answer. A signed request's `client_scope_ref` is covered by its signature but not checked against a grant, which a run does not retain. A replay attempt the controller never sent carries no request; it MUST be admitted as its own pre-effect failure and evidences nothing. A readiness proof's nonce is drawn by the member's own verifier, so the bundle does not prove when it was signed.

#### Scenario: Re-judged runs assemble and verify
- GIVEN a retained workload run and a retained replay, membership-probe, runbook and soak run, each bounded-valid on the bundle's environment and binding and selected for the declared cohort
- WHEN each is bundled for a class that admits its kind and the bundle is verified, alone or against a policy
- THEN it is admitted with the same evidence ref.

#### Scenario: Metadata, a missing summary or selection, or failed content is refused
- GIVEN a run that is only its summary, a run without its summary or its selection, a selection the summary does not bind, a workload run whose import does not hold, a transcript that does not validate, or a soak whose report its samples do not yield
- WHEN it is bundled, or a bundle naming it is verified alone or against a policy
- THEN it is refused, naming the missing or failed content.

#### Scenario: A run of one scenario cannot claim another
- GIVEN a membership-probe run that also retains a replay transcript, with its summary relabelled or its selection reselected as a replay
- WHEN it is bundled for either class
- THEN it is refused as `run-scenario-conflict` or `summary-scenario`.

#### Scenario: Replay and runbook content must cover what was selected
- GIVEN a replay missing a survivor's replay step or a final read, or a runbook whose steps ran their actions on fewer hosts or other commands than the selected plan names
- WHEN it is bundled
- THEN it is refused as `run-transcript`.

#### Scenario: Runs are judged one at a time within a bound
- GIVEN a bundle of two runs
- WHEN it is assembled
- THEN every artifact is digested first, each run is then judged from only its judged files, one run after the other, and a bound one byte smaller than a run's judged files refuses it as `run-judged-bytes`.

#### Scenario: A workload run on another binding is refused
- GIVEN a workload run whose selection or members' readiness names another startup source binding, or whose selection or rail names another environment or run
- WHEN it is bundled for the bundle's binding and environment
- THEN it is refused as `run-binding`, `run-environment` or `run-identity`.

#### Scenario: A non-workload run's binding rests on its summary and selection
- GIVEN a bounded-valid replay, membership-probe, runbook or soak run whose summary and selection name the bundle's environment and binding
- WHEN it is bundled for a class that admits its kind
- THEN it is admitted, and the bundle claims nothing about the binding beyond the summary and selection.
