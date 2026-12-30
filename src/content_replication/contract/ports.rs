use molten_core::content_replication::*;

use super::super::*;

pub trait AuthorityPort {
    fn observe(&mut self, manifest: &Manifest) -> crate::failures::Result<AuthorityObservation>;
}

pub trait IdentityPort {
    fn observe(&mut self, manifest: &Manifest) -> crate::failures::Result<IdentityObservation>;
}

pub trait MembershipPort {
    fn observe(&mut self, manifest: &Manifest) -> crate::failures::Result<MembershipObservation>;
}

pub trait PlacementPort {
    fn observe(&mut self, manifest: &Manifest) -> crate::failures::Result<PlacementObservation>;
}

pub trait TimePort {
    fn observe(&mut self, manifest: &Manifest) -> crate::failures::Result<TimeObservation>;
}

pub trait ResourcePort {
    fn reserve(&mut self, plan: &Plan) -> crate::failures::Result<ResourceObservation>;
}

pub trait ContentPort {
    fn inventory(&mut self, manifest: &Manifest) -> crate::failures::Result<Inventory>;

    fn verify(
        &mut self,
        action: &Action,
        envelope: &TransferEnvelope,
    ) -> crate::failures::Result<VerificationObservation>;

    fn cleanup(&mut self, action: &Action, admission: &CleanupObservation) -> crate::failures::Result<String>;
}

pub trait TransportPort {
    fn fetch(&mut self, action: &Action) -> crate::failures::Result<TransferOutcome>;
}

pub trait DurablePort {
    fn load_history(&mut self, manifest: &Manifest) -> crate::failures::Result<Vec<PriorOperation>>;

    fn store_operation(&mut self, operation: &PriorOperation) -> crate::failures::Result<String>;

    fn store_status(&mut self, status: &CanonicalReplicationRecord) -> crate::failures::Result<String>;
}

// r[impl molten.content_replication.retention_confidentiality]
pub trait RetentionPort {
    fn acquire_pin(&mut self, action: &Action) -> crate::failures::Result<PinObservation>;

    /// First-class cryptographic-erasure barrier hook evaluated after transfer
    /// envelope validation and before replica verification. Returning `Err`
    /// refuses sync fail-closed (defeating stale-peer resurrection).
    fn verify_erasure_barrier(
        &mut self,
        _action: &Action,
        _envelope: &TransferEnvelope,
    ) -> crate::failures::Result<Option<String>> {
        Ok(None)
    }

    fn authorize_cleanup(&mut self, action: &Action) -> crate::failures::Result<CleanupObservation>;
}

pub trait ObservationPort {
    fn publish_plan(&mut self, plan: &CanonicalReplicationRecord) -> crate::failures::Result<()>;

    fn publish_operation(&mut self, operation: &CanonicalReplicationRecord) -> crate::failures::Result<()>;

    fn publish_status(&mut self, status: &CanonicalReplicationRecord) -> crate::failures::Result<()>;
}

pub trait ReceiptPort {
    fn publish_receipt(&mut self, receipt: &CanonicalReplicationRecord) -> crate::failures::Result<()>;
}
