//! Authority records. Each record keeps the canonical value it was parsed from or built as, in the
//! caller's value representation `V`.

use molten_preserves_core::model::PackedValue;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity<V = PackedValue> {
    pub identity_ref: String,
    pub identity_type: String,
    pub id: String,
    pub display_name: String,
    pub key_refs: Vec<String>,
    pub parent_refs: Vec<String>,
    pub metadata_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Capability {
    pub capability: String,
    pub scope: String,
    pub attenuation: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context<V = PackedValue> {
    pub context_ref: String,
    pub subject_ref: String,
    pub capabilities: Vec<Capability>,
    pub delegation_refs: Vec<String>,
    pub not_before: Option<u64>,
    pub expires_at: Option<u64>,
    pub revocation_refs: Vec<String>,
    pub key_refs: Vec<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Revocation<V = PackedValue> {
    pub revocation_ref: String,
    pub target_kind: String,
    pub target_ref: String,
    pub reason: String,
    pub effective_at: u64,
    pub issuer_ref: String,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt<V = PackedValue> {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub context_ref: Option<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Admission<V = PackedValue> {
    pub decision: String,
    pub receipt: Receipt<V>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveRef<V = PackedValue> {
    pub live_ref: String,
    pub context_ref: String,
    pub scope: String,
    pub attenuation: String,
    pub expires_at: Option<u64>,
    pub evidence_refs: Vec<String>,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorityGrantCurrentness {
    pub decision: String,
    pub diagnostics: Vec<String>,
}

crate::carrier::value_carrier!(Identity {
    identity_ref,
    identity_type,
    id,
    display_name,
    key_refs,
    parent_refs,
    metadata_refs,
});

crate::carrier::value_carrier!(Context {
    context_ref,
    subject_ref,
    capabilities,
    delegation_refs,
    not_before,
    expires_at,
    revocation_refs,
    key_refs,
    policy_refs,
    evidence_refs,
});

crate::carrier::value_carrier!(Revocation {
    revocation_ref,
    target_kind,
    target_ref,
    reason,
    effective_at,
    issuer_ref,
    evidence_refs,
});

crate::carrier::value_carrier!(Receipt {
    receipt_ref,
    operation,
    decision,
    context_ref,
});

crate::carrier::value_carrier!(LiveRef {
    live_ref,
    context_ref,
    scope,
    attenuation,
    expires_at,
    evidence_refs,
});

impl<V> Admission<V> {
    /// The same admission with its receipt value converted by `convert`.
    pub fn try_map_value<W, E>(self, convert: impl FnOnce(V) -> Result<W, E>) -> Result<Admission<W>, E> {
        Ok(Admission {
            decision: self.decision,
            receipt: self.receipt.try_map_value(convert)?,
        })
    }
}
