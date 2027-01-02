//! Peer session facade over the kernel's session state machine.

pub use molten_catalog_upgrades_core::peering::EventKind;
pub use molten_catalog_upgrades_core::peering::Profile;
pub use molten_catalog_upgrades_core::peering::Record;
pub use molten_catalog_upgrades_core::peering::StateKind;
pub use molten_catalog_upgrades_core::peering::TransitionDecision;
pub use molten_catalog_upgrades_core::peering::TransitionInput;
pub use molten_catalog_upgrades_core::peering::transition_decision;

pub type TransitionReceipt = molten_catalog_upgrades_core::peering::TransitionReceipt<preserves::IOValue>;

pub fn profile_value(profile: &Profile) -> molten_node_host::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peering::profile_value(profile))
}

pub fn record_value(session: &Record) -> molten_node_host::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peering::record_value(session))
}

pub fn apply_transition(input: &TransitionInput) -> molten_node_host::error::Result<TransitionReceipt> {
    molten_catalog_upgrades_core::peering::apply_transition(input)?.try_map_value(super::shell_value)
}

pub fn record_as_authority_denial(
    request: molten_catalog_upgrades_core::peering::SessionDenialRequest<'_>,
) -> molten_node_host::error::Result<TransitionReceipt> {
    molten_catalog_upgrades_core::peering::record_as_authority_denial(request)?.try_map_value(super::shell_value)
}
