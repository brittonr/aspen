pub const EXTERNAL_DIGEST_CID_SHA2_256: &str = "cid-sha2-256";
pub const EXTERNAL_DIGEST_CID_SHA2_512: &str = "cid-sha2-512";
pub const EXTERNAL_DIGEST_BLAKE3: &str = "blake3";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraversalDescriptor {
    pub traversal_kind: String,
    pub root_refs: Vec<String>,
    pub visited_refs: Vec<String>,
    pub order: String,
    pub filters: Vec<String>,
    pub inline_policy: String,
    pub resource_bound: u64,
    pub replay_bound: u64,
    pub policy_refs: Vec<String>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalInventorySummary {
    pub verified_refs: Vec<String>,
    pub chunk_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraversalPlan {
    pub decision: String,
    pub descriptor_ref: String,
    pub local_inventory_ref: String,
    pub selected_refs: Vec<String>,
    pub already_present_refs: Vec<String>,
    pub fetch_refs: Vec<String>,
    pub diagnostics: Vec<String>,
    pub replayable: bool,
    pub receipt_value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraversalResponseInput<'a> {
    pub plan: &'a TraversalPlan,
    pub response_refs: &'a [String],
    pub inline_data_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraversalResponseReceipt {
    pub decision: String,
    pub diagnostics: Vec<String>,
    pub receipt_value: preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalDigestMappingInput<'a> {
    pub algorithm: &'a str,
    pub external_digest: &'a str,
    pub bytes: &'a [u8],
    pub expected_content_ref: &'a str,
    pub evidence_refs: &'a [String],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalDigestMappingReceipt {
    pub decision: String,
    pub content_ref: String,
    pub external_digest: String,
    pub diagnostics: Vec<String>,
    pub receipt_value: preserves::IOValue,
}
