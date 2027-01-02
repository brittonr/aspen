//! Policy gate receipts, the receipt index, and evidence refs.

use alloc::collections::*;

use super::records::*;
use crate::carrier::*;
use crate::denial::*;
use crate::fault::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// The runtime spine policy gate: an envelope passes only when it carries the required capability.
pub fn policy_gate_receipt(envelope: &Envelope, required_capability: &str) -> PolicyGateReceipt {
    let has_capability = envelope.capabilities.iter().any(|capability| capability.as_str() == required_capability);
    let diagnostics = if has_capability {
        Vec::new()
    } else {
        vec![format!("missing capability {required_capability}")]
    };
    let decision = if diagnostics.is_empty() { "pass" } else { "deny" };
    PolicyGateReceipt {
        envelope_ref: envelope.canonical_hash(),
        decision: decision.to_string(),
        predicate: "runtime-spine-policy-gate-v1".to_string(),
        diagnostics,
    }
}

pub fn validate_cairn_receipt_ref(reference: &str) -> core::result::Result<(), RuntimeBoundaryError> {
    super::delegation::invalid_ref(molten_preserves_core::view::FieldLabel("cairn-receipt"), reference)
}

pub fn valence_evidence_ref(reference: impl Into<String>, claim: impl Into<String>) -> Result<ValenceEvidenceRef> {
    let evidence_ref = reference.into();
    crate::denial::validate_content_ref(&evidence_ref)?;
    Ok(ValenceEvidenceRef {
        evidence_ref,
        claim: claim.into(),
    })
}

/// Receipt refs by key; every stored ref is a canonical content ref.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReceiptIndex {
    entries: BTreeMap<String, String>,
}

impl ReceiptIndex {
    pub fn insert(&mut self, key: impl Into<String>, receipt_ref: impl Into<String>) -> Result<()> {
        let receipt_ref = receipt_ref.into();
        crate::denial::validate_content_ref(&receipt_ref)?;
        self.entries.insert(key.into(), receipt_ref);
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }
}
