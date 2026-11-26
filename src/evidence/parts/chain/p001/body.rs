#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainAppend {
    pub link_ref: String,
    pub payload_ref: String,
    pub head_before: Option<String>,
    pub head_after: String,
    pub predicate_receipt_ref: String,
    pub receipt_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainVerify {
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
    pub receipt_value: IoValue,
}

struct CheckpointVerifyReceiptValidationInput<'a> {
    root: &'a Path,
    value: &'a IoValue,
    chain: &'a ChainScope,
    anchor_link_ref: &'a str,
    head_ref: &'a str,
    range_predicate_ref: &'a str,
}

struct RangeBindingInput<'a> {
    root: &'a Path,
    value: &'a IoValue,
    chain: &'a ChainScope,
    anchor_link_ref: &'a str,
    head_ref: &'a str,
    range_predicate_ref: &'a str,
}

struct ForkDetectionInput<'a> {
    root: &'a Path,
    index: &'a ChainIndex,
    chain: &'a ChainScope,
    chain_refs: &'a [String],
    discovered_heads: &'a [String],
    selected_head: Option<&'a str>,
    fork_policy: ChainForkPolicy,
    diagnostics: &'a mut Vec<ChainDiagnostic>,
}

struct StoreChainForkEvidenceInput<'a> {
    root: &'a Path,
    chain: &'a ChainScope,
    parent_ref: Option<&'a str>,
    child_refs: &'a [String],
    selected_head: Option<&'a str>,
    fork_policy: ChainForkPolicy,
}

struct StoreChainPredicateReceiptInput<'a> {
    root: &'a Path,
    receipt: ChainPredicateReceiptValueInput<'a>,
}

struct SegmentPredicateReceiptsInput<'a> {
    root: &'a Path,
    decision: &'a str,
    chain: &'a ChainScope,
    anchor_ref: Option<&'a str>,
    expected_head: Option<&'a str>,
    discovered_heads: &'a [String],
    verified_links: &'a [String],
    payload_refs: &'a [String],
    diagnostics: &'a [ChainDiagnostic],
    fork_policy: ChainForkPolicy,
}

#[derive(Debug, Clone, Copy)]
struct LinkWalkInput<'a> {
    root: &'a Path,
    index: &'a ChainIndex,
    chain: &'a ChainScope,
    anchor_ref: Option<&'a str>,
    head_ref: &'a str,
}

#[derive(Debug, Default)]
struct WalkState {
    reverse_segment: Vec<String>,
    payload_refs: OrderedSet<String>,
    seen_refs: OrderedSet<String>,
}

struct WalkOutput {
    verified_links: Vec<String>,
    payload_refs: Vec<String>,
}

struct FinishInput<'a> {
    root: &'a Path,
    decision: String,
    chain: &'a ChainScope,
    anchor_ref: Option<&'a str>,
    expected_head: Option<&'a str>,
    discovered_heads: Vec<String>,
    verified_links: Vec<String>,
    payload_refs: Vec<String>,
    diagnostics: Vec<ChainDiagnostic>,
    predicate_receipt_refs: Vec<String>,
    fork_policy: ChainForkPolicy,
}
