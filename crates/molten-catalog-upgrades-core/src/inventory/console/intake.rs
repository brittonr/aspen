//! `catalog-mcp-request-v1` values, request and receipt parsing, and the operator summary.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::inventory::console::argv::*;
use crate::inventory::console::*;
use crate::inventory::fields::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A parsed agent request: its tool, arguments, and the visibility its arguments name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request<V = PackedValue> {
    pub request_ref: String,
    pub tool: String,
    pub args: Vec<V>,
    pub visibility: VisibilityInput,
    pub value: V,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Receipt<V = PackedValue> {
    pub receipt_ref: String,
    pub tool: String,
    pub decision: String,
    pub request_ref: String,
    pub response_ref: String,
    pub catalog_receipt_ref: Option<String>,
    pub value: V,
}

impl<V> Request<V> {
    /// The same request over another value type.
    pub fn try_map_values<W, E>(
        self,
        mut map: impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<Request<W>, E> {
        Ok(Request {
            request_ref: self.request_ref,
            tool: self.tool,
            args: self.args.into_iter().map(&mut map).collect::<core::result::Result<_, _>>()?,
            visibility: self.visibility,
            value: map(self.value)?,
        })
    }
}

impl<V> Receipt<V> {
    /// The same receipt carrying `value`, the representation it was parsed from.
    pub fn with_value<W>(self, value: W) -> Receipt<W> {
        Receipt {
            receipt_ref: self.receipt_ref,
            tool: self.tool,
            decision: self.decision,
            request_ref: self.request_ref,
            response_ref: self.response_ref,
            catalog_receipt_ref: self.catalog_receipt_ref,
            value,
        }
    }
}

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn mcp_request_value(tool: &str, args: Vec<PackedValue>) -> Result<PackedValue> {
    validate_non_empty(tool, molten_preserves_core::view::FieldLabel("catalog MCP tool"))?;
    molten_preserves_core::bounded::ensure_count_at_most(args.len(), MAX_ARGS, "catalog MCP args")?;
    Ok(record("catalog-mcp-request-v1", vec![
        string(CATALOG_MCP_REQUEST_SCHEMA),
        record("tool", vec![string(tool)]),
        record("args", vec![sequence(args)]),
        checks_value(&passing(&["read-only-surface", "no-registry-path-identity", "redacted-default"])),
    ]))
}

pub fn parse_mcp_request(value: &PackedValue) -> Result<Request> {
    let fields = value
        .symbol_record_fields("catalog-mcp-request-v1", 4)
        .ok_or_else(|| KernelError::invalid_harness("expected <catalog-mcp-request-v1 ...>"))?;
    require_schema(
        &fields[0],
        CATALOG_MCP_REQUEST_SCHEMA,
        molten_preserves_core::view::FieldLabel("catalog MCP request"),
    )?;
    let checks = parse_checks(&fields[3], MCP)?;
    require_check(&checks, "read-only-surface", molten_preserves_core::view::FieldLabel("catalog MCP request"))?;
    let args = record_args(&fields[2])?;
    let visibility = visibility_from_args(&args)?;
    debug_assert!(!checks.is_empty());
    debug_assert!(args.len() <= MAX_ARGS);
    Ok(Request {
        request_ref: canonical_hash(value),
        tool: record_string(&fields[1], "tool")?,
        args,
        visibility,
        value: value.clone(),
    })
}

fn record_args(value: &PackedValue) -> Result<Vec<PackedValue>> {
    let items = required_sequence(record_field(value, "args")?, "args")?;
    molten_preserves_core::bounded::ensure_count_at_most(items.len(), MAX_ARGS, "args")?;
    Ok(items.to_vec())
}

pub fn parse_mcp_receipt(value: &PackedValue) -> Result<Receipt> {
    let fields = value
        .symbol_record_fields("catalog-mcp-receipt-v1", 9)
        .ok_or_else(|| KernelError::invalid_harness("expected <catalog-mcp-receipt-v1 ...>"))?;
    require_schema(
        &fields[0],
        CATALOG_MCP_RECEIPT_SCHEMA,
        molten_preserves_core::view::FieldLabel("catalog MCP receipt"),
    )?;
    let checks = parse_checks(&fields[8], MCP)?;
    require_check(&checks, "canonical-receipt", molten_preserves_core::view::FieldLabel("catalog MCP receipt"))?;
    debug_assert!(!checks.is_empty());
    debug_assert_eq!(fields.len(), 9);
    Ok(Receipt {
        receipt_ref: canonical_hash(value),
        tool: record_string(&fields[1], "tool")?,
        decision: record_string(&fields[2], "decision")?,
        request_ref: record_ref(&fields[3], "request")?,
        response_ref: record_ref(&fields[4], "response")?,
        catalog_receipt_ref: record_optional_ref(&fields[5], "catalog-receipt")?,
        value: value.clone(),
    })
}

/// The one-line summary `catalog show` prints for an agent request or receipt. The response
/// arity 8 is the shell's: real responses have 9 fields and fall through to the denial.
pub fn summary(value: &PackedValue) -> Result<String> {
    if let Ok(receipt) = parse_mcp_receipt(value) {
        return Ok(format!(
            "catalog MCP receipt tool={} decision={} request={} response={}",
            receipt.tool, receipt.decision, receipt.request_ref, receipt.response_ref
        ));
    }
    if let Ok(request) = parse_mcp_request(value) {
        return Ok(format!("catalog MCP request tool={} ref={}", request.tool, request.request_ref));
    }
    if value.symbol_record_fields("catalog-mcp-response-v1", 8).is_some() {
        return Ok(format!("catalog MCP response ref={}", canonical_hash(value)));
    }
    Err(KernelError::invalid_harness("unsupported catalog MCP artifact for show"))
}
