use super::*;

pub(super) type IoValue = preserves::IOValue;

pub(super) type LocalStorePath = crate::local_store::Locator;
pub(super) type OrderedMap<K, V> = std::collections::BTreeMap<K, V>;
pub(super) type Path = std::path::Path;
pub(super) type Value<T> = preserves::Value<T>;
pub(super) type Failure = crate::failures::Failure;
pub(super) type Result<T> = crate::failures::Result<T>;

pub(super) const EVIDENCE_CHAIN_SEGMENT_BUNDLE_SCHEMA: &str = crate::codec::EVIDENCE_CHAIN_SEGMENT_BUNDLE_SCHEMA;
pub(super) const EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA: &str = crate::codec::EVIDENCE_CHAIN_VERIFY_RECEIPT_SCHEMA;
pub(super) const CHAIN_RECEIPT_SCHEMA: &str = crate::codec::IROH_CHAIN_EXCHANGE_RECEIPT_SCHEMA;
pub(super) const REPRO_RECEIPT_SCHEMA: &str = crate::codec::IROH_REPRO_EXCHANGE_RECEIPT_SCHEMA;

pub(super) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    crate::codec::canonical_bytes(value)
}

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(super) fn content_ref_from_bytes(bytes: &[u8]) -> String {
    crate::codec::content_ref_from_bytes(bytes)
}

pub(super) fn content_ref_hex(value: &str) -> Result<&str> {
    crate::codec::content_ref_hex(value)
}

pub(super) fn parse_canonical_bytes(bytes: &[u8]) -> Result<IoValue> {
    crate::codec::parse_canonical_bytes(bytes)
}

pub(super) fn record(label: &'static str, fields: Vec<IoValue>) -> IoValue {
    crate::codec::record(label, fields)
}

pub(super) fn sequence(values: Vec<IoValue>) -> IoValue {
    crate::codec::sequence(values)
}

pub(super) fn string(value: impl AsRef<str>) -> IoValue {
    crate::codec::string(value)
}

pub(super) fn validate_content_ref(value: &str) -> Result<()> {
    crate::codec::validate_content_ref(value)
}

pub(super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

pub(super) const MAX_CHAIN_BUNDLE_ARTIFACTS: usize = 100_000;
pub(super) const MAX_CHAIN_BUNDLE_CHECKPOINTS: usize = 10_000;

pub type CapabilityExchangeRoot = crate::local_store::ExchangeStoreRoot;

pub fn open_capability_exchange_root(root: &Path) -> Result<CapabilityExchangeRoot> {
    crate::local_store::ExchangeStoreRoot::open(root)
}

const _: () = assert!(MAX_CHAIN_BUNDLE_ARTIFACTS <= 1_000_000);
const _: () = assert!(MAX_CHAIN_BUNDLE_CHECKPOINTS <= 100_000);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repro {
    pub ticket: String,
    pub bundle_ref: String,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainSegment {
    pub ticket: String,
    pub bundle_ref: String,
    pub chain: crate::lineage::ChainScope,
    pub anchor_ref: Option<String>,
    pub head_ref: Option<String>,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChainSegmentBundle {
    pub(super) bundle_ref: String,
    pub(super) chain: crate::lineage::ChainScope,
    pub(super) anchor_ref: Option<String>,
    pub(super) head_ref: Option<String>,
    pub(super) artifacts: Vec<ChainBundleArtifact>,
    pub(super) verify_receipt_refs: Vec<String>,
    pub(super) checkpoint_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ChainBundleArtifact {
    pub(super) kind: String,
    pub(super) artifact_ref: String,
    pub(super) value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ParsedChainVerifyReceipt {
    pub(super) decision: String,
    pub(super) chain: crate::lineage::ChainScope,
    pub(super) anchor_ref: Option<String>,
    pub(super) expected_head: Option<String>,
    pub(super) discovered_heads: Vec<String>,
    pub(super) verified_links: Vec<String>,
    pub(super) payload_refs: Vec<String>,
    pub(super) predicate_refs: Vec<String>,
    pub(super) diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct FetchBundleInput<'a, Root: ?Sized = Path> {
    pub root: &'a Root,
    pub ticket: &'a str,
    pub expected_bundle_ref: Option<&'a str>,
    pub peer: &'a str,
    pub out: Option<&'a Path>,
    pub ledger_root: Option<&'a Path>,
}

#[derive(Debug, Clone, Copy)]
pub struct PublishChainSegmentInput<'a, Root: ?Sized = Path> {
    pub iroh_root: &'a Root,
    pub ledger_root: &'a Path,
    pub chain: &'a crate::lineage::ChainScope,
    pub anchor_ref: Option<&'a str>,
    pub expected_head: Option<&'a str>,
    pub node: &'a str,
    pub fork_policy: crate::lineage::ChainForkPolicy,
}

#[derive(Debug, Clone, Copy)]
pub struct FetchChainSegmentInput<'a, Root: ?Sized = Path> {
    pub iroh_root: &'a Root,
    pub ticket: &'a str,
    pub expected_bundle_ref: Option<&'a str>,
    pub peer: &'a str,
    pub ledger_root: &'a Path,
    pub fork_policy: crate::lineage::ChainForkPolicy,
}

pub(super) struct ChainSegmentBundleValueInput<'a> {
    pub(super) chain: &'a crate::lineage::ChainScope,
    pub(super) anchor_ref: Option<&'a str>,
    pub(super) head_ref: Option<&'a str>,
    pub(super) artifacts: &'a [IoValue],
    pub(super) verify_receipt_refs: &'a [String],
    pub(super) checkpoint_refs: &'a [String],
}

pub(super) struct ValidateChainBundleInput<'a> {
    pub(super) chain: &'a crate::lineage::ChainScope,
    pub(super) anchor_ref: Option<&'a str>,
    pub(super) head_ref: Option<&'a str>,
    pub(super) artifacts: &'a [ChainBundleArtifact],
    pub(super) verify_receipt_refs: &'a [String],
    pub(super) checkpoint_refs: &'a [String],
    pub(super) fork_policy: crate::lineage::ChainForkPolicy,
}

pub(super) struct ChainReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) decision: &'a str,
    pub(super) node: &'a str,
    pub(super) peer: &'a str,
    pub(super) ticket: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) verify_receipt_refs: &'a [String],
    pub(super) checkpoint_refs: &'a [String],
}

pub(super) struct ReceiptValueInput<'a> {
    pub(super) operation: &'a str,
    pub(super) decision: &'a str,
    pub(super) node: &'a str,
    pub(super) peer: &'a str,
    pub(super) ticket: &'a str,
    pub(super) bundle_ref: &'a str,
    pub(super) verify_ref: Option<&'a str>,
}

pub fn publish_bundle(root: &Path, bundle: &IoValue, node: &str) -> Result<Repro> {
    let root = open_capability_exchange_root(root)?;
    publish_bundle_with_root(&root, bundle, node)
}

pub fn publish_bundle_with_root(root: &CapabilityExchangeRoot, bundle: &IoValue, node: &str) -> Result<Repro> {
    let verify_receipt = crate::testbed::repro_verify_receipt_value(bundle)?;
    let bundle_ref = canonical_hash(bundle)?;
    let bytes = canonical_bytes(bundle)?;
    let blob_ref = content_ref_from_bytes(&bytes);
    if blob_ref != bundle_ref {
        return Err(Failure::invalid_harness("Iroh publish bundle blob ref does not match bundle ref"));
    }
    debug_assert_eq!(blob_ref, bundle_ref);
    root.root().write(&blob_store_path(&bundle_ref)?, &bytes)?;
    let ticket = format!("iroh-local:{bundle_ref}");
    debug_assert!(ticket.ends_with(&bundle_ref));
    let verify_ref = canonical_hash(&verify_receipt)?;
    let receipt_value = receipt_value(&ReceiptValueInput {
        operation: "publish",
        decision: "pass",
        node,
        peer: "local",
        ticket: &ticket,
        bundle_ref: &bundle_ref,
        verify_ref: Some(&verify_ref),
    });
    Ok(Repro {
        ticket,
        bundle_ref,
        receipt_value,
    })
}

pub fn fetch_bundle(input: &FetchBundleInput<'_>) -> Result<Repro> {
    let root = open_capability_exchange_root(input.root)?;
    fetch_bundle_with_root(&FetchBundleInput {
        root: &root,
        ticket: input.ticket,
        expected_bundle_ref: input.expected_bundle_ref,
        peer: input.peer,
        out: input.out,
        ledger_root: input.ledger_root,
    })
}

pub fn fetch_bundle_with_root(input: &FetchBundleInput<'_, CapabilityExchangeRoot>) -> Result<Repro> {
    let advertised_ref = input
        .ticket
        .strip_prefix("iroh-local:")
        .ok_or_else(|| Failure::invalid_harness("unsupported Iroh repro ticket; expected iroh-local:<bundle-ref>"))?;
    if let Some(expected_bundle_ref) = input.expected_bundle_ref
        && expected_bundle_ref != advertised_ref
    {
        return Err(Failure::invalid_harness(format!(
            "Iroh repro ticket advertises bundle {advertised_ref}, expected {expected_bundle_ref}"
        )));
    }
    let bytes = input.root.root().read(&blob_store_path(advertised_ref)?)?;
    let bundle = parse_canonical_bytes(&bytes)?;
    let bundle_ref = canonical_hash(&bundle)?;
    if bundle_ref != advertised_ref {
        return Err(Failure::invalid_harness(format!(
            "Iroh fetched blob content hashes to {bundle_ref}, expected advertised bundle {advertised_ref}"
        )));
    }
    debug_assert_eq!(bundle_ref, advertised_ref);
    let verify_receipt = crate::testbed::repro_verify_receipt_value(&bundle)?;
    if let Some(out) = input.out {
        write_explicit_bundle_output(out, &bundle)?;
    }
    if let Some(ledger_root) = input.ledger_root {
        crate::journal::import_artifact(ledger_root, &bundle)?;
        crate::journal::import_artifact(ledger_root, &verify_receipt)?;
    }
    let verify_ref = canonical_hash(&verify_receipt)?;
    debug_assert!(!verify_ref.is_empty());
    let receipt_value = receipt_value(&ReceiptValueInput {
        operation: "fetch",
        decision: "pass",
        node: "local",
        peer: input.peer,
        ticket: input.ticket,
        bundle_ref: &bundle_ref,
        verify_ref: Some(&verify_ref),
    });
    Ok(Repro {
        ticket: input.ticket.to_string(),
        bundle_ref,
        receipt_value,
    })
}
