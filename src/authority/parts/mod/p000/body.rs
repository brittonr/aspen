type IoValue = preserves::IOValue;
type Value<T> = preserves::Value<T>;
type MoltenError = crate::error::Failure;
type Result<T> = crate::error::Result<T>;

fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::preserves_rail::canonical_hash(value)
}

fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::record(label, fields)
}

fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::preserves_rail::sequence(values)
}

fn string(value: impl AsRef<str>) -> IoValue {
    crate::preserves_rail::string(value)
}

fn u64_value(value: u64) -> IoValue {
    crate::preserves_rail::u64_value(value)
}

fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::preserves_rail::value_to_iovalue(value)
}

type RuntimeAssertion = crate::runtime::RuntimeAssertion;
#[cfg(test)]
type RuntimeValue = crate::runtime::RuntimeValue;

use molten_capability_authority_core::authority::capability_allows_current_action;
use molten_capability_authority_core::authority::AUTHORITY_DEFAULT_GRANT_EPOCH;
pub use molten_capability_authority_core::authority::AuthorityGrantCurrentness;
pub use molten_capability_authority_core::authority::CAPABILITY_SCOPE_NON_CLAIM;
pub use molten_capability_authority_core::authority::Capability;
pub use molten_capability_authority_core::authority::ContextValueInput;
pub use molten_capability_authority_core::authority::IdentityValueInput;
pub use molten_capability_authority_core::authority::ReceiptValueInput;
pub use molten_capability_authority_core::authority::RevocationValueInput;

const AUTHORITY_CURRENTNESS_DIAGNOSTIC_CAPACITY: usize = 8;

pub type Identity = molten_capability_authority_core::authority::Identity<preserves::IOValue>;
pub type Context = molten_capability_authority_core::authority::Context<preserves::IOValue>;
pub type Revocation = molten_capability_authority_core::authority::Revocation<preserves::IOValue>;
pub type Receipt = molten_capability_authority_core::authority::Receipt<preserves::IOValue>;
pub type Admission = molten_capability_authority_core::authority::Admission<preserves::IOValue>;
pub type LiveRef = molten_capability_authority_core::authority::LiveRef<preserves::IOValue>;
pub type AuthorityGrantCurrentnessInput<'a> =
    molten_capability_authority_core::authority::AuthorityGrantCurrentnessInput<'a, preserves::IOValue>;
/// Caller-independent facts for [`admit_authority`] and [`gatekeeper_resolve_live_ref`]; see the
/// kernel type for the trust rule.
pub type AuthorityAdmissionInput<'a> =
    molten_capability_authority_core::authority::AuthorityAdmissionInput<'a, preserves::IOValue>;

#[derive(Clone, Copy)]
struct ScopeCheck<'a> {
    context: &'a Context,
    requested_capability: &'a str,
    requested_operation: &'a str,
    requested_scope: &'a str,
    logical_time: u64,
    revocations: &'a [Revocation],
}

struct AdmissionReceiptInput<'a> {
    operation: &'a str,
    decision: String,
    context: &'a Context,
    capability: &'a str,
    scope: &'a str,
    logical_time: u64,
    diagnostics: &'a [String],
}
