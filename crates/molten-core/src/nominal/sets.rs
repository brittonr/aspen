use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorityReferenceSet {
    pub holder: PrincipalRef,
    pub session: SessionRef,
    pub context: AuthorityContextRef,
    pub delegation: DelegationRef,
    pub revocation: RevocationRef,
    pub key: KeyRef,
    pub policy: PolicyRef,
    pub resource: ResourceRef,
    pub evidence: EvidenceRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionReferenceSet {
    pub node: PageRef,
    pub actor: ActorRef,
    pub service: ServiceRef,
    pub session: SessionRef,
    pub operation: OperationRef,
    pub resource: ResourceRef,
}

// r[impl molten.authority.nominal_references.artifact_core.distinct]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactReferenceSet {
    pub artifact: ArtifactRef,
    pub evidence: EvidenceRef,
    pub operation: OperationRef,
    pub receipt: ReceiptRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalReferenceSet {
    pub artifact: ArtifactRef,
    pub evidence: EvidenceRef,
    pub receipt: ReceiptRef,
    pub current_authority: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorityDecision {
    Allow,
    Deny,
}
