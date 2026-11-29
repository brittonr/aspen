//! Peer session facade over the kernel's session state machine.

pub use molten_catalog_upgrades_core::peer::EventKind;
pub use molten_catalog_upgrades_core::peer::Profile;
pub use molten_catalog_upgrades_core::peer::Record;
pub use molten_catalog_upgrades_core::peer::StateKind;
pub use molten_catalog_upgrades_core::peer::TransitionDecision;
pub use molten_catalog_upgrades_core::peer::TransitionInput;
pub use molten_catalog_upgrades_core::peer::transition_decision;

pub type TransitionReceipt = molten_catalog_upgrades_core::peer::TransitionReceipt<preserves::IOValue>;

pub fn profile_value(profile: &Profile) -> crate::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peer::profile_value(profile))
}

pub fn record_value(session: &Record) -> crate::error::Result<preserves::IOValue> {
    super::shell_value(molten_catalog_upgrades_core::peer::record_value(session))
}

pub fn apply_transition(input: &TransitionInput) -> crate::error::Result<TransitionReceipt> {
    molten_catalog_upgrades_core::peer::apply_transition(input)?.try_map_value(super::shell_value)
}

pub fn record_as_authority_denial(session_ref: &str, operation: &str) -> crate::error::Result<TransitionReceipt> {
    molten_catalog_upgrades_core::peer::record_as_authority_denial(session_ref, operation)?
        .try_map_value(super::shell_value)
}
