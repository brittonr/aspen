//! Peer subscription facade over the kernel's projection admission.

pub use molten_catalog_upgrades_core::peering::ProjectionRequest;
pub use molten_catalog_upgrades_core::peering::SubscriptionGrant;

pub type ProjectionReceipt = molten_catalog_upgrades_core::peering::ProjectionReceipt<preserves::IOValue>;

pub fn subscription_grant_value(grant: &SubscriptionGrant) -> molten_node_host::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peering::subscription_grant_value(grant))
}

pub fn validate_subscription_projection(
    grant: &SubscriptionGrant,
    request: &ProjectionRequest,
) -> molten_node_host::error::Result<ProjectionReceipt> {
    molten_catalog_upgrades_core::peering::validate_subscription_projection(grant, request)?
        .try_map_value(super::shell_value)
}
