pub(super) struct Input {
    pub(super) artifact_kind: Option<String>,
    pub(super) ledger_kind: Option<String>,
    pub(super) schema_ref: Option<String>,
    pub(super) structural_fingerprint: Option<String>,
    pub(super) effect_ref: Option<String>,
    pub(super) policy_ref: Option<String>,
    pub(super) capability_ref: Option<String>,
    pub(super) evidence_ref: Option<String>,
    pub(super) dependency_ref: Option<String>,
    pub(super) dependent_ref: Option<String>,
    pub(super) receipt_operation: Option<String>,
    pub(super) receipt_decision: Option<String>,
    pub(super) transcript_status: Option<String>,
    pub(super) upgrade_status: Option<String>,
    pub(super) text: Option<String>,
}

pub(super) fn filters(input: Input) -> Vec<molten::inventory::Filter> {
    [
        input.artifact_kind.map(molten::inventory::Filter::ArtifactKind),
        input.ledger_kind.map(molten::inventory::Filter::LedgerKind),
        input.schema_ref.map(molten::inventory::Filter::SchemaRef),
        input.structural_fingerprint.map(molten::inventory::Filter::StructuralFingerprint),
        input.effect_ref.map(molten::inventory::Filter::EffectRef),
        input.policy_ref.map(molten::inventory::Filter::PolicyRef),
        input.capability_ref.map(molten::inventory::Filter::CapabilityRef),
        input.evidence_ref.map(molten::inventory::Filter::EvidenceRef),
        input.dependency_ref.map(molten::inventory::Filter::DependencyRef),
        input.dependent_ref.map(molten::inventory::Filter::DependentRef),
        input.receipt_operation.map(molten::inventory::Filter::ReceiptOperation),
        input.receipt_decision.map(molten::inventory::Filter::ReceiptDecision),
        input.transcript_status.map(molten::inventory::Filter::TranscriptStatus),
        input.upgrade_status.map(molten::inventory::Filter::UpgradeStatus),
        input.text.map(molten::inventory::Filter::Text),
    ]
    .into_iter()
    .flatten()
    .collect()
}
