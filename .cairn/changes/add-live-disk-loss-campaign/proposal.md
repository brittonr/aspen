## Why

Aspen R7 fixes the first risk of the external production-readiness review: one lost disk left two of three static voters for good. Change `recover-single-member-disk-loss` makes a voter that starts over an empty Raft namespace rebuild on its own: it votes and acknowledges nothing until every other voter has reported its term, fences one term above those reports, and votes again only after catching up.

That mechanism is not yet admitted behaviour of the production environment `onix-home-lan-3vm-v1`:

- the live cohort campaign has no fault that loses a member's Raft state, so no run can evidence the rebuild;
- the evidence import knows no such fault, and the production evidence classes have no class for it;
- the environment declaration still places `disk-loss` out of model.

## What Changes

- **Fault mechanism (`disk-loss`).** `live_reliability::fault::Mechanism::DiskLoss { endpoint, down_ms }`, admitted like a process restart (one cohort member, generic 120 s bounds). The campaign driver SIGKILLs and stops the member's coordination unit, deletes exactly its Raft namespace (`<state root>/ledger/coordination/fabric-durability.redb` and `<state root>/ledger/coordination/snapshots`, the files the full-cohort reset deletes) once the process is gone, and starts it after `down_ms`. Identity, grants and authority stay. The effect record states the before and after PIDs, the paths targeted and those removed, and the rebuild the member reported.
- **Probe surface.** An unchallenged probe answers a new advisory field `rebuild`: `rebuilding` while the answering process rebuilds lost Raft state, then `rebuilt` for the rest of that process; absent for a process that started as a voter. The host derives it from the replica's aggregate health status `rebuilding` (set by `recover-single-member-disk-loss`).
- **Fail-closed observation.** A disk loss whose wipe left any of the namespace, whose store did not exist, or whose member never reported a rebuild is not applied (`fault-not-applied`); a rebuild never reported finished is not recovered. Such a run is `bounded-live-incomplete` and does not import.
- **Import.** Intake binds the `disk_loss` effect record (exact namespace under one state root, store removed, nothing left, rebuild entered and finished, a new PID) and refuses a wipe in any other fault's record; import admits the `disk-loss` mechanism.
- **Production evidence class.** `single-member-disk-loss` joins `RequiredEvidenceClasses` (Nickel) and `PRODUCTION_EVIDENCE_CLASSES` (coordination-core kernel and its parser), so bundles and `verify-policy-evidence` accept a disk-loss run for it and a policy without it is denied.
- **Declaration.** `FailureClasses` gains `single-member-disk-loss`; `RequiredOutOfModel` replaces `disk-loss` with `multi-member-disk-loss`; nothing the failure model describes, nor the unqualified `disk-loss`, may be out of model. `onix-home-lan-3vm-v1` describes the automatic rebuild and its bound.
- **Authoring.** `faults.ncl` `disk_loss`, `contracts.ncl` `DiskLoss`, and a `disk_loss` selection in `cohort-campaign.ncl` targeting `deployment.disk_loss_node` (default: the first host).

## Impact

- **Files:** `crates/molten-reliability-model-core/src/{fault.rs,tests/fault.rs}`; `src/reliability/campaign/{admission/actions.rs,execution/driver.rs,faulting/{faults,faultphases,diskloss,disklosstests}.rs,simulation/*,mod.rs}`; `src/reliability/import/{intake/{rail,effect}.rs,intake/faults/*,evidence/observationchecks.rs}`; `src/reliability/public/protocol.rs`; `src/reliability/service/{host/{probe,runtime}.rs,host/runtime/routetests.rs}`; `crates/molten-coordination-core/src/roster/{engine/mod.rs,tests/config/production.rs}`; `config/live-reliability/**`, `config/consensus-production-admission/**`; `flake.nix` (`live-reliability-profiles`); `tests/parts/cliharness/{p031,p032}`; docs.
- **Wire:** the probe `Response` gains the optional `rebuild` field. Controller and members move together, as with `leader_id`.
- **Policy:** fifteen evidence classes; every policy must now bind `single-member-disk-loss`. No policy is registered, so nothing admitted changes. The declaration's `failure_model_ref` changes.
- **Non-claims:** a dry run is not evidence; two or more members losing state at once, a guest image lost with its keys, and a member restored from a stale backup stay out of model; the rebuild report is advisory and unsigned, and evidence still rests on the signed readiness probe.
