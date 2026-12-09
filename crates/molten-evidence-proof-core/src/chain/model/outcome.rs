//! The results of appending to and verifying a chain. Both carry their canonical receipt value
//! `V`: packed values from the kernel, the shell's `IOValue` after [`ChainAppend::try_map_value`].

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainAppend<V = molten_preserves_core::model::PackedValue> {
    pub link_ref: String,
    pub payload_ref: String,
    pub head_before: Option<String>,
    pub head_after: String,
    pub predicate_receipt_ref: String,
    pub receipt_ref: String,
    pub receipt_value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainVerify<V = molten_preserves_core::model::PackedValue> {
    pub decision: String,
    pub chain: ChainScope,
    pub anchor_ref: Option<String>,
    pub expected_head: Option<String>,
    pub discovered_heads: Vec<String>,
    pub verified_links: Vec<String>,
    pub payload_refs: Vec<String>,
    pub diagnostics: Vec<ChainDiagnostic>,
    pub predicate_receipt_refs: Vec<String>,
    pub receipt_ref: String,
    pub receipt_value: V,
}

impl<V> ChainAppend<V> {
    /// The same append with its receipt value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<ChainAppend<W>, E> {
        Ok(ChainAppend {
            link_ref: self.link_ref,
            payload_ref: self.payload_ref,
            head_before: self.head_before,
            head_after: self.head_after,
            predicate_receipt_ref: self.predicate_receipt_ref,
            receipt_ref: self.receipt_ref,
            receipt_value: map(self.receipt_value)?,
        })
    }
}

impl<V> ChainVerify<V> {
    /// The same verification with its receipt value converted by `map`.
    pub fn try_map_value<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<ChainVerify<W>, E> {
        Ok(ChainVerify {
            decision: self.decision,
            chain: self.chain,
            anchor_ref: self.anchor_ref,
            expected_head: self.expected_head,
            discovered_heads: self.discovered_heads,
            verified_links: self.verified_links,
            payload_refs: self.payload_refs,
            diagnostics: self.diagnostics,
            predicate_receipt_refs: self.predicate_receipt_refs,
            receipt_ref: self.receipt_ref,
            receipt_value: map(self.receipt_value)?,
        })
    }
}
