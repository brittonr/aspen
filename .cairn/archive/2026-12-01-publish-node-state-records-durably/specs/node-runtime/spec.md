# Node runtime deltas

## ADDED Requirements

### Requirement: Records a later start reads survive a power cut whole
r[molten.node.restart_record_publication] The node daemon MUST write every record a later start or serve run reads to admit a restart, classify the previous run or bound a supervised serve run (the init configuration, profile resolution, identity receipt and identity; the startup receipt; the current-run binding; the node lock; the health receipt, whether written by `node status`, a clean restart or a classified restart; the run's classification and shutdown observations; the shutdown receipt; the control-service lock; the control-service run receipts; and the control ingress envelopes) through a synchronized stage committed by rename or, for the control-service lock, by a link that never replaces an existing lock, followed by a directory synchronization, so that a power cut leaves each record absent, previous or new and whole, never empty or partial. Removing the node lock, the control-service lock, the shutdown receipt or a terminal observation MUST synchronize the parent directory. A permission-denied open of such a publication's lock, stage or leaf MUST be reported as the typed `NodeStateWriteOpenDenied` naming the record, so `node status` on a read-only state root still fails with `NodeStatusHealthOpenDenied` and changes nothing. A start MUST keep denying a second start while the first run's startup has no clean shutdown receipt, and a serve run MUST keep denying a second serve run while a control-service lock exists. A record that is empty or does not decode MUST still be denied, by the classification, the supervised-run count or the ingress scan, with a diagnostic naming the record as torn (empty, or undecodable with its length) that differs from the diagnostic of a record that decodes to a conflicting value.

#### Scenario: A cut during the startup publication keeps the previous run classifiable
- GIVEN an interrupted run with its startup, current-run binding and node lock
- WHEN a classified restart is cut after its new startup stage is synchronized and before it is committed
- THEN the previous startup receipt is unchanged and whole
- AND the next classified start recovers the previous run instead of denying with `Unexpected(Eof)`, and leaves no stage behind.

#### Scenario: A cut during the control-service lock publication leaves no lock
- GIVEN an interrupted run
- WHEN a serve run is cut while publishing its control-service lock
- THEN no control-service lock exists, empty or otherwise
- AND the next classified start recovers the previous run.

#### Scenario: The locks still exclude a second run
- GIVEN a running node whose startup has no shutdown receipt, or whose control-service lock is held
- WHEN a second start under `deny` or a second serve run is attempted
- THEN the start is refused with the unchanged restart denial and the root is unchanged, or the serve run is denied with zero ticks and the lock unchanged
- AND a control-service lock created by another run between the absence check and the commit is never replaced: the publication fails and that lock is unchanged.

#### Scenario: A record torn by an older binary is denied by name
- GIVEN an interrupted run whose node lock, startup receipt or control-service lock is zero-length, or whose control-service lock does not decode
- WHEN a classified start runs
- THEN it is denied and only its denial receipt is written
- AND the diagnostics name `torn node-state record <path>: empty (0 bytes)` or `undecodable (<n> bytes)` for that record, while a lock that binds another startup is reported without the torn diagnostic.

#### Scenario: A cut during the status health publication keeps the previous run classifiable
- GIVEN an interrupted run whose `node status` wrote a health receipt
- WHEN a later `node status` is cut after its health stage is synchronized and before it is committed
- THEN the previous health receipt is unchanged and whole
- AND the next classified start recovers the previous run.

#### Scenario: A read-only state root still denies the status health write with the typed failure
- GIVEN a running node whose state root has mode 0500 and no health receipt
- WHEN `node status` runs as the root's owner
- THEN it fails with `NodeStatusHealthOpenDenied` naming `health-receipt.preserves` with errno 13
- AND the state root is unchanged, with no lock, stage or leaf left.

#### Scenario: A cut service-run receipt does not wedge supervised serve runs
- GIVEN a supervised serve run cut while publishing its service-run receipt
- WHEN the next supervised serve run starts
- THEN no service-run receipt exists, empty or otherwise, and the run passes.

#### Scenario: A torn service-run receipt or ingress envelope is named
- GIVEN a zero-length service-run receipt or ingress envelope left by an older binary
- WHEN a supervised serve run counts its prior runs, or a serve run scans its ingress topic
- THEN the run fails, naming `torn node-state record <path>: empty (0 bytes)` for that record.
