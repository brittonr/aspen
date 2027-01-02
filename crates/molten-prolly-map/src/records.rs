use molten_core::prolly_map::*;

pub const PROLLY_PUBLICATION_RECEIPT_SCHEMA: &str = "molten.prolly-map-publication-receipt.v1";
pub const PROLLY_PUBLICATION_RECEIPT_RECORD: &str = "molten-prolly-map-publication-receipt-v1";

const PROLLY_RECEIPT_DOMAIN: &str = "onixresearch.molten.prolly-map-publication-receipt.v1";
const MAX_PROLLY_RECEIPT_BYTES: usize = 262_144;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PublicationStatus {
    Applied,
    AlreadyApplied,
    AppliedAfterReconciliation,
    NotAppliedAfterReconciliation,
    Stale,
    Unknown,
}

impl PublicationStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::AlreadyApplied => "already-applied",
            Self::AppliedAfterReconciliation => "applied-after-reconciliation",
            Self::NotAppliedAfterReconciliation => "not-applied-after-reconciliation",
            Self::Stale => "stale",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationReceipt {
    pub schema: String,
    pub map_id: String,
    pub prior_root_ref: Option<RootRef>,
    pub next_root_ref: RootRef,
    pub generation: u64,
    pub staged_block_refs: Vec<PageRef>,
    pub status: PublicationStatus,
    pub authorizes_future_mutation: bool,
    pub deletion_authorized: bool,
    pub non_claims: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CanonicalPublicationReceipt {
    pub receipt_ref: String,
    pub status: PublicationStatus,
    pub value: preserves::IOValue,
    pub bytes: Vec<u8>,
}

pub fn receipt_non_claims() -> Vec<String> {
    vec![
        "receipt-does-not-grant-authority".to_string(),
        "receipt-does-not-authorize-deletion".to_string(),
        "receipt-does-not-prove-durability-beyond-observed-transaction".to_string(),
        "receipt-does-not-prove-database-correctness".to_string(),
        "receipt-does-not-establish-release-eligibility".to_string(),
    ]
}

pub fn canonical_publication_receipt(
    receipt: &PublicationReceipt,
) -> molten_node_host::error::Result<CanonicalPublicationReceipt> {
    let is_header_valid = receipt.schema == PROLLY_PUBLICATION_RECEIPT_SCHEMA && !receipt.map_id.is_empty();
    let is_grants_absent = !receipt.authorizes_future_mutation && !receipt.deletion_authorized;
    let is_claims_matched = receipt.non_claims == receipt_non_claims();
    if !is_header_valid || !is_grants_absent || !is_claims_matched {
        return Err(molten_node_host::error::Failure::invalid_harness("Prolly publication receipt is invalid"));
    }
    let value = record(PROLLY_PUBLICATION_RECEIPT_RECORD, vec![
        field("schema", string(&receipt.schema)),
        field("map-id", string(&receipt.map_id)),
        field("prior-root-ref", optional_ref(receipt.prior_root_ref.as_ref())),
        field("next-root-ref", string(receipt.next_root_ref.as_str())),
        field("generation", number(receipt.generation)),
        field(
            "staged-block-refs",
            sequence(receipt.staged_block_refs.iter().map(|item| string(item.as_str())).collect()),
        ),
        field("status", string(receipt.status.as_str())),
        field("authorizes-future-mutation", boolean(receipt.authorizes_future_mutation)),
        field("deletion-authorized", boolean(receipt.deletion_authorized)),
        field("non-claims", sequence(receipt.non_claims.iter().map(string).collect())),
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&value)?;
    if bytes.len() > MAX_PROLLY_RECEIPT_BYTES {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "Prolly publication receipt exceeds its byte bound",
        ));
    }
    let mut hasher = blake3::Hasher::new_derive_key(PROLLY_RECEIPT_DOMAIN);
    hasher.update(&bytes);
    debug_assert_eq!(receipt.schema, PROLLY_PUBLICATION_RECEIPT_SCHEMA);
    debug_assert!(bytes.len() <= MAX_PROLLY_RECEIPT_BYTES);
    Ok(CanonicalPublicationReceipt {
        receipt_ref: format!("blake3:{}", hasher.finalize().to_hex()),
        status: receipt.status,
        value,
        bytes,
    })
}

fn optional_ref(value: Option<&RootRef>) -> preserves::IOValue {
    value.map_or_else(|| record("none", Vec::new()), |value| record("some", vec![string(value.as_str())]))
}

fn boolean(value: bool) -> preserves::IOValue {
    record(if value { "true" } else { "false" }, Vec::new())
}

fn number(value: u64) -> preserves::IOValue {
    molten_preserves_shell::u64_value(value)
}

fn string(value: impl AsRef<str>) -> preserves::IOValue {
    molten_preserves_shell::string(value.as_ref())
}

fn sequence(values: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values)
}

fn field(label: &'static str, value: preserves::IOValue) -> preserves::IOValue {
    record(label, vec![value])
}

fn record(label: &'static str, fields: Vec<preserves::IOValue>) -> preserves::IOValue {
    molten_preserves_shell::record(label, fields)
}
