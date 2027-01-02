//! Catalog summaries, query results, short-id resolutions and receipts, generic over the
//! canonical value type (`PackedValue` here, `IOValue` in the shell).

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::inventory::records::frames::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary<V = PackedValue> {
    pub artifact_ref: String,
    pub artifact_kind: String,
    pub payload_ref: String,
    pub name_refs: Vec<String>,
    pub schema_refs: Vec<String>,
    pub dependency_refs: Vec<String>,
    pub dependent_refs: Vec<String>,
    pub effect_manifest_ref: Option<String>,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
    pub classifications: Vec<String>,
    pub visibility_decision: String,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryResult<V = PackedValue> {
    pub query_ref: String,
    pub result_ref: String,
    pub decision: String,
    pub items: Vec<V>,
    pub diagnostics: Vec<String>,
    pub value: V,
    pub receipt_value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortIdResolution<V = PackedValue> {
    pub prefix: String,
    pub full_ref: Option<String>,
    pub candidates: Vec<String>,
    pub decision: String,
    pub value: V,
    pub receipt_value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt<V = PackedValue> {
    pub receipt_ref: String,
    pub operation: String,
    pub decision: String,
    pub query_ref: String,
    pub result_ref: Option<String>,
    pub refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub value: V,
}

impl<V> QueryResult<V> {
    /// The same result over another value type.
    pub fn try_map_values<W, E>(
        self,
        mut map: impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<QueryResult<W>, E> {
        Ok(QueryResult {
            query_ref: self.query_ref,
            result_ref: self.result_ref,
            decision: self.decision,
            items: self.items.into_iter().map(&mut map).collect::<core::result::Result<_, _>>()?,
            diagnostics: self.diagnostics,
            value: map(self.value)?,
            receipt_value: map(self.receipt_value)?,
        })
    }
}

impl<V> ShortIdResolution<V> {
    /// The same resolution over another value type.
    pub fn try_map_values<W, E>(
        self,
        mut map: impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<ShortIdResolution<W>, E> {
        Ok(ShortIdResolution {
            prefix: self.prefix,
            full_ref: self.full_ref,
            candidates: self.candidates,
            decision: self.decision,
            value: map(self.value)?,
            receipt_value: map(self.receipt_value)?,
        })
    }
}

impl<V> Receipt<V> {
    /// The same receipt carrying `value`, the representation it was parsed from.
    pub fn with_value<W>(self, value: W) -> Receipt<W> {
        Receipt {
            receipt_ref: self.receipt_ref,
            operation: self.operation,
            decision: self.decision,
            query_ref: self.query_ref,
            result_ref: self.result_ref,
            refs: self.refs,
            diagnostics: self.diagnostics,
            value,
        }
    }
}

/// The passing result and receipt of `operation` over `items`.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn finish_query(
    operation: &str,
    query_value: &PackedValue,
    items: Vec<PackedValue>,
    diagnostics: Vec<String>,
) -> Result<QueryResult> {
    let query_ref = canonical_hash(query_value);
    let decision = "pass";
    let result_checks = [
        ("visibility-filtered", "pass"),
        ("canonical-result-ref", "pass"),
        ("no-name-identity", "pass"),
    ];
    let result_value = result_value(
        ResultHeader {
            query_ref: &query_ref,
            decision: decision,
        },
        &items,
        &diagnostics,
        &result_checks,
    )?;
    let result_ref = canonical_hash(&result_value);
    let refs = receipt_refs(
        ReceiptPair {
            query_ref: &query_ref,
            result_ref: &result_ref,
        },
        &items,
    )?;
    let receipt_value = receipt_value(&ReceiptValueInput {
        operation,
        decision,
        query_ref: &query_ref,
        result_ref: Some(&result_ref),
        refs: &refs,
        diagnostics: &diagnostics,
        checks: &[
            ("canonical-result-ref", "pass"),
            ("visibility-filtered", "pass"),
            ("no-name-identity", "pass"),
        ],
    })?;
    debug_assert!(!query_ref.is_empty());
    debug_assert!(!result_ref.is_empty());
    Ok(QueryResult {
        query_ref,
        result_ref,
        decision: decision.to_string(),
        items,
        diagnostics,
        value: result_value,
        receipt_value,
    })
}

struct ReceiptPair<'a> {
    query_ref: &'a str,
    result_ref: &'a str,
}

fn receipt_refs(pair: ReceiptPair<'_>, items: &[PackedValue]) -> Result<Vec<String>> {
    let label = "catalog receipt refs";
    let mut refs = Vec::new();
    molten_preserves_core::bounded::push(&mut refs, pair.query_ref.to_string(), MAX_CATALOG_REFS, label)?;
    molten_preserves_core::bounded::push(&mut refs, pair.result_ref.to_string(), MAX_CATALOG_REFS, label)?;
    for item in items {
        molten_preserves_core::bounded::push(&mut refs, canonical_hash(item), MAX_CATALOG_REFS, label)?;
    }
    Ok(refs)
}
