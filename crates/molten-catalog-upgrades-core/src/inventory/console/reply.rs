//! Agent call outcomes: the `catalog-mcp-response-v1` and `catalog-mcp-receipt-v1` values of an
//! answered, refused, or failed request.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::schema::*;

use crate::failure::*;
use crate::inventory::console::*;
use crate::inventory::fields::*;
use crate::inventory::records::frames::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

const ANSWERED_CHECKS: [(&str, &str); 6] = [
    ("read-only-tool", "pass"),
    ("catalog-core-receipt-bound", "pass"),
    ("visibility-check", "pass"),
    ("capability-check", "pass"),
    ("redacted-default", "pass"),
    ("full-ref-expansion", "pass"),
];

const REFUSED_CHECKS: [(&str, &str); 4] = [
    ("read-only-tool", "fail"),
    ("mutating-tools-denied", "pass"),
    ("visibility-check", "pass"),
    ("capability-check", "pass"),
];

const FAILED_CHECKS: [(&str, &str); 5] = [
    ("read-only-tool", "pass"),
    ("fail-closed-diagnostics", "pass"),
    ("visibility-check", "pass"),
    ("capability-check", "pass"),
    ("redacted-default", "pass"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call<V = PackedValue> {
    pub request: Request<V>,
    pub decision: String,
    pub response_ref: String,
    pub response_value: V,
    pub receipt_value: V,
    pub catalog_receipt_ref: Option<String>,
}

/// What the catalog operation a tool ran returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub decision: String,
    pub result_ref: String,
    pub value: PackedValue,
    pub catalog_receipt_value: PackedValue,
    pub diagnostics: Vec<String>,
}

impl From<QueryResult> for Answer {
    fn from(result: QueryResult) -> Self {
        Self {
            decision: result.decision,
            result_ref: result.result_ref,
            value: result.value,
            catalog_receipt_value: result.receipt_value,
            diagnostics: result.diagnostics,
        }
    }
}

impl From<ShortIdResolution> for Answer {
    fn from(resolution: ShortIdResolution) -> Self {
        Self {
            decision: resolution.decision,
            result_ref: canonical_hash(&resolution.value),
            value: resolution.value,
            catalog_receipt_value: resolution.receipt_value,
            diagnostics: Vec::new(),
        }
    }
}

impl<V> Call<V> {
    /// The same call over another value type.
    pub fn try_map_values<W, E>(
        self,
        mut map: impl FnMut(V) -> core::result::Result<W, E>,
    ) -> core::result::Result<Call<W>, E> {
        Ok(Call {
            request: self.request.try_map_values(&mut map)?,
            decision: self.decision,
            response_ref: self.response_ref,
            response_value: map(self.response_value)?,
            receipt_value: map(self.receipt_value)?,
            catalog_receipt_ref: self.catalog_receipt_ref,
        })
    }
}

/// The call of a tool that is not on the read-only allow-list.
// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn refuse(request: Request) -> Result<Call> {
    let diagnostics = vec!["catalog MCP tool is not in the read-only allow-list".to_string()];
    build_call(request, "deny", None, diagnostics, &REFUSED_CHECKS)
}

/// The call whose catalog operation answered.
pub fn answer(request: Request, answer: &Answer) -> Result<Call> {
    let decision = answer.decision.as_str();
    build_call(request, decision, Some(answer), answer.diagnostics.clone(), &ANSWERED_CHECKS)
}

/// The fail-closed call whose routing or catalog operation was denied with `diagnostic`.
pub fn fail(request: Request, diagnostic: String) -> Result<Call> {
    build_call(request, "deny", None, vec![diagnostic], &FAILED_CHECKS)
}

fn build_call(
    request: Request,
    decision: &str,
    answer: Option<&Answer>,
    diagnostics: Vec<String>,
    checks: &[(&str, &str)],
) -> Result<Call> {
    validate_decision(decision, molten_preserves_core::view::FieldLabel(MCP))?;
    let catalog_receipt_ref = answer.map(|answer| canonical_hash(&answer.catalog_receipt_value));
    let reply = Envelope {
        tool: &request.tool,
        decision,
        request_ref: &request.request_ref,
        result_ref: answer.map(|answer| answer.result_ref.as_str()),
        catalog_receipt_ref: catalog_receipt_ref.as_deref(),
        diagnostics: &diagnostics,
        checks,
    };
    let response_value = reply.response(answer.map(|answer| &answer.value))?;
    let response_ref = canonical_hash(&response_value);
    let receipt_value = reply.receipt(&response_ref)?;
    debug_assert!(!response_ref.is_empty());
    debug_assert!(!decision.is_empty());
    Ok(Call {
        decision: decision.to_string(),
        request,
        response_ref,
        response_value,
        receipt_value,
        catalog_receipt_ref,
    })
}

/// The fields a response and its receipt share.
struct Envelope<'a> {
    tool: &'a str,
    decision: &'a str,
    request_ref: &'a str,
    result_ref: Option<&'a str>,
    catalog_receipt_ref: Option<&'a str>,
    diagnostics: &'a [String],
    checks: &'a [(&'a str, &'a str)],
}

impl Envelope<'_> {
    fn response(&self, payload: Option<&PackedValue>) -> Result<PackedValue> {
        validate_non_empty(self.tool, molten_preserves_core::view::FieldLabel("catalog MCP response tool"))?;
        validate_decision(self.decision, molten_preserves_core::view::FieldLabel(MCP))?;
        validate_ref(self.request_ref, molten_preserves_core::view::FieldLabel("catalog MCP response request ref"))?;
        if let Some(result_ref) = self.result_ref {
            validate_ref(result_ref, molten_preserves_core::view::FieldLabel("catalog MCP response result ref"))?;
        }
        if let Some(catalog_receipt_ref) = self.catalog_receipt_ref {
            validate_ref(
                catalog_receipt_ref,
                molten_preserves_core::view::FieldLabel("catalog MCP response catalog receipt ref"),
            )?;
        }
        let payload = payload.cloned().unwrap_or_else(|| record("none", Vec::new()));
        debug_assert!(!self.tool.is_empty());
        debug_assert!(!self.request_ref.is_empty());
        Ok(record("catalog-mcp-response-v1", vec![
            string(CATALOG_MCP_RESPONSE_SCHEMA),
            record("tool", vec![string(self.tool)]),
            record("decision", vec![string(self.decision)]),
            record("request", vec![string(self.request_ref)]),
            record("result", vec![optional_ref_value(self.result_ref)]),
            record("payload", vec![payload]),
            record("catalog-receipt", vec![optional_ref_value(self.catalog_receipt_ref)]),
            record("diagnostics", vec![strings_value(self.diagnostics)]),
            checks_value(self.checks),
        ]))
    }

    fn receipt(&self, response_ref: &str) -> Result<PackedValue> {
        let refs = self.call_refs(response_ref)?;
        validate_non_empty(self.tool, molten_preserves_core::view::FieldLabel("catalog MCP receipt tool"))?;
        validate_decision(self.decision, molten_preserves_core::view::FieldLabel(MCP))?;
        validate_ref(self.request_ref, molten_preserves_core::view::FieldLabel("catalog MCP receipt request ref"))?;
        validate_ref(response_ref, molten_preserves_core::view::FieldLabel("catalog MCP receipt response ref"))?;
        if let Some(catalog_receipt_ref) = self.catalog_receipt_ref {
            validate_ref(
                catalog_receipt_ref,
                molten_preserves_core::view::FieldLabel("catalog MCP receipt catalog receipt ref"),
            )?;
        }
        validate_refs(&refs, "catalog MCP receipt ref")?;
        let leading = [("canonical-receipt", "pass"), ("mutating-tools-denied", "pass")];
        let all_checks = with_leading_checks(&leading, self.checks, "catalog MCP receipt checks")?;
        debug_assert!(all_checks.len() >= leading.len());
        debug_assert!(!response_ref.is_empty());
        Ok(record("catalog-mcp-receipt-v1", vec![
            string(CATALOG_MCP_RECEIPT_SCHEMA),
            record("tool", vec![string(self.tool)]),
            record("decision", vec![string(self.decision)]),
            record("request", vec![string(self.request_ref)]),
            record("response", vec![string(response_ref)]),
            record("catalog-receipt", vec![optional_ref_value(self.catalog_receipt_ref)]),
            record("refs", vec![refs_sequence(&sorted_unique(&refs))]),
            record("diagnostics", vec![strings_value(self.diagnostics)]),
            checks_value(&all_checks),
        ]))
    }

    fn call_refs(&self, response_ref: &str) -> Result<Vec<String>> {
        let label = "catalog MCP call refs";
        let mut refs = Vec::new();
        molten_preserves_core::bounded::push(&mut refs, self.request_ref.to_string(), MAX_REFS, label)?;
        molten_preserves_core::bounded::push(&mut refs, response_ref.to_string(), MAX_REFS, label)?;
        if let Some(reference) = self.result_ref {
            molten_preserves_core::bounded::push(&mut refs, reference.to_string(), MAX_REFS, label)?;
        }
        if let Some(reference) = self.catalog_receipt_ref {
            molten_preserves_core::bounded::push(&mut refs, reference.to_string(), MAX_REFS, label)?;
        }
        Ok(refs)
    }
}
