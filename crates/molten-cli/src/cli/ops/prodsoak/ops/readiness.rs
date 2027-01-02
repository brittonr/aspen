mod operations;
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
        super::Command::DeploymentProfile(args) => operations::drills::deployment_profile(*args),
        super::Command::BackupRestoreDrill(args) => operations::drills::backup_restore_drill(*args),
        super::Command::UpgradeRollbackDrill(args) => operations::drills::upgrade_rollback_drill(*args),
        super::Command::ObservabilitySlo(args) => operations::drills::observability_slo(*args),
        super::Command::RunbookCheck(args) => operations::drills::runbook_check(*args),
        super::Command::PilotDecision(args) => operations::drills::pilot_decision(*args),
        super::Command::ReleaseCandidateGate(args) => operations::check::release_candidate_gate(*args),
        super::Command::ThreatModel(args) => security::threat_model(*args),
        super::Command::SecurityDrill(args) => security::drill(*args),
        super::Command::RedactionAudit(args) => security::redaction_audit(*args),
        super::Command::SupplyChainReview(args) => security::supply_chain_review(*args),
        super::Command::BoundaryNegativeSuite(args) => security::boundary_negative_suite(*args),
        super::Command::IncidentResponseDrill(args) => security::incident_response_drill(*args),
        super::Command::SecurityReadinessReport(args) => security::report(*args),
        _ => return Err(super::wrong_handler("readiness")),
    }?;
    let reference = molten::codec::canonical_hash(&emission.value)?;
    debug_assert!(!reference.is_empty());
    debug_assert!(!emission.kind.is_empty());
    super::emit_value(
        emission.out.as_ref(),
        &emission.value,
        &format!(
            "prod-readiness {} ref={} decision={} subject={}",
            emission.kind, reference, emission.decision, emission.subject
        ),
    )
}
