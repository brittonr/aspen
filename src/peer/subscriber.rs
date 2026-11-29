//! Peer subscription facade over the kernel's projection admission.

pub use molten_catalog_upgrades_core::peer::ProjectionRequest;
pub use molten_catalog_upgrades_core::peer::SubscriptionGrant;

pub type ProjectionReceipt = molten_catalog_upgrades_core::peer::ProjectionReceipt<preserves::IOValue>;

pub fn subscription_grant_value(grant: &SubscriptionGrant) -> crate::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peer::subscription_grant_value(grant))
}

pub fn validate_subscription_projection(
    grant: &SubscriptionGrant,
    request: &ProjectionRequest,
) -> crate::error::Result<ProjectionReceipt> {
    molten_catalog_upgrades_core::peer::validate_subscription_projection(grant, request)?
        .try_map_value(super::shell_value)
}
