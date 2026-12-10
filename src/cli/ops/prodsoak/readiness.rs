#[path = "readiness/operations.rs"]
mod operations;
#[path = "readiness/security.rs"]
mod security;

pub(super) struct Emission {
    pub value: preserves::IOValue,
    pub out: Option<super::FilePath>,
    pub kind: &'static str,
    pub subject: String,
    pub decision: String,
}

pub(super) fn run(command: super::Command) -> super::Outcome<()> {
    let emission = match command {
        super::Command::DeploymentProfile(args) => operations::deployment_profile(*args),
        super::Command::BackupRestoreDrill(args) => operations::backup_restore_drill(*args),
        super::Command::UpgradeRollbackDrill(args) => operations::upgrade_rollback_drill(*args),
        super::Command::ObservabilitySlo(args) => operations::observability_slo(*args),
        super::Command::RunbookCheck(args) => operations::runbook_check(*args),
        super::Command::PilotDecision(args) => operations::pilot_decision(*args),
        super::Command::ReleaseCandidateGate(args) => operations::release_candidate_gate(*args),
        super::Command::ThreatModel(args) => security::threat_model(*args),
        super::Command::SecurityDrill(args) => security::drill(*args),
        super::Command::RedactionAudit(args) => security::redaction_audit(*args),
        super::Command::SupplyChainReview(args) => security::supply_chain_review(*args),
        super::Command::BoundaryNegativeSuite(args) => security::boundary_negative_suite(*args),
        super::Command::IncidentResponseDrill(args) => security::incident_response_drill(*args),
        super::Command::SecurityReadinessReport(args) => security::report(*args),
        _ => return Err(super::wrong_handler("readiness")),
    }?;
    let reference = molten::preserves_rail::canonical_hash(&emission.value)?;
    super::emit_value(
        emission.out.as_ref(),
        &emission.value,
        &format!(
            "prod-readiness {} ref={} decision={} subject={}",
            emission.kind, reference, emission.decision, emission.subject
        ),
    )
}
