pub(super) type BtreeSet<T> = std::collections::BTreeSet<T>;
pub(super) type IoValue = preserves::IOValue;
pub(super) type Failure = crate::failures::Failure;
pub(super) type Path = std::path::Path;
pub(super) type Result<T> = crate::failures::Result<T>;
pub(super) type RuntimeAssertion = crate::engine::RuntimeAssertion;
pub(super) type Value<T> = preserves::Value<T>;

pub(super) mod chunk_store {
    pub(in super::super) struct IrohFetchSpec<'a> {
        pub(in super::super) iroh_root: &'a super::Path,
        pub(in super::super) dest_root: &'a super::Path,
        pub(in super::super) ticket: &'a str,
        pub(in super::super) expected_manifest_ref: Option<&'a str>,
        pub(in super::super) peer: &'a str,
    }

    #[cfg(test)]
    pub(in super::super) struct IrohPublishSpec<'a> {
        pub(in super::super) store_root: &'a super::Path,
        pub(in super::super) iroh_root: &'a super::Path,
        pub(in super::super) manifest_ref: &'a str,
        pub(in super::super) node: &'a str,
    }

    pub(in super::super) fn fetch_iroh_blobs(spec: &IrohFetchSpec<'_>) -> super::Result<crate::blocks::ChunkIrohFetch> {
        crate::blocks::fetch_iroh_blobs(spec.iroh_root, spec.dest_root, crate::blocks::IrohFetchRequest {
            ticket: spec.ticket,
            expected_manifest_ref: spec.expected_manifest_ref,
            peer: spec.peer,
        })
    }

    #[cfg(test)]
    pub(in super::super) fn publish_iroh_blobs(
        spec: &IrohPublishSpec<'_>,
    ) -> super::Result<crate::blocks::ChunkIrohPublish> {
        crate::blocks::publish_iroh_blobs(spec.store_root, spec.iroh_root, crate::blocks::IrohPublishRequest {
            manifest_ref: spec.manifest_ref,
            node: spec.node,
        })
    }

    #[cfg(test)]
    pub(in super::super) fn put_bytes(
        root: &super::Path,
        object_kind: &str,
        bytes: &[u8],
        chunk_size_bytes: u64,
    ) -> super::Result<crate::blocks::ChunkPut> {
        crate::blocks::put_bytes(root, object_kind, bytes, chunk_size_bytes)
    }

    #[cfg(test)]
    pub(in super::super) fn read_object(
        root: &super::Path,
        manifest_ref: &str,
    ) -> super::Result<crate::blocks::ChunkRead> {
        crate::blocks::read_object(root, manifest_ref)
    }
}

pub(super) mod ledger {
    pub(in super::super) fn artifact_kind(value: &super::IoValue) -> &'static str {
        crate::journal::artifact_kind(value)
    }

    pub(in super::super) fn import_artifact(
        root: &super::Path,
        artifact: &super::IoValue,
    ) -> super::Result<crate::journal::Import> {
        crate::journal::import_artifact(root, artifact)
    }

    pub(in super::super) fn list_artifacts(root: &super::Path) -> super::Result<Vec<crate::journal::Entry>> {
        crate::journal::list_artifacts(root)
    }

    pub(in super::super) fn read_artifact(root: &super::Path, artifact_ref: &str) -> super::Result<super::IoValue> {
        crate::journal::read_artifact(root, artifact_ref)
    }
}

pub(super) const ANNOUNCEMENT_SCHEMA: &str = crate::codec::FEDERATION_ANNOUNCEMENT_SCHEMA;
pub(super) const INVENTORY_SCHEMA: &str = crate::codec::FEDERATION_INVENTORY_SCHEMA;
pub(super) const RECEIPT_SCHEMA: &str = crate::codec::FEDERATION_RECEIPT_SCHEMA;
pub(super) const SIGNATURE_ALGORITHM: &str = crate::proofs::SIGNATURE_ALGORITHM;

pub(super) fn canonical_bytes(value: &IoValue) -> Result<Vec<u8>> {
    crate::codec::canonical_bytes(value)
}

pub(super) fn canonical_hash(value: &IoValue) -> Result<String> {
    crate::codec::canonical_hash(value)
}

pub(super) fn content_ref_from_bytes(bytes: &[u8]) -> String {
    crate::codec::content_ref_from_bytes(bytes)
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

pub(super) fn value_to_iovalue(value: &Value<IoValue>) -> IoValue {
    crate::codec::value_to_iovalue(value)
}

pub const ANNOUNCEMENT_PURPOSE: &str = "federation-announcement";
pub const INVENTORY_PURPOSE: &str = "federation-inventory";
pub const RESOURCE_ARTIFACT: &str = "artifact";
pub const RESOURCE_CHUNK_MANIFEST: &str = "chunk-manifest";

pub(super) const MAX_RESOURCES: usize = 4096;
pub(super) const MAX_ASSERTIONS: usize = 8192;

const _: () = assert!(MAX_RESOURCES <= 100_000);
const _: () = assert!(MAX_ASSERTIONS <= 100_000);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub resource_type: String,
    pub resource_ref: String,
    pub schema: String,
    pub transport: String,
    pub source_peer: String,
}

impl Resource {
    pub fn new(
        resource_type: impl Into<String>,
        resource_ref: impl Into<String>,
        schema: impl Into<String>,
        transport: impl Into<String>,
        source_peer: impl Into<String>,
    ) -> Self {
        Self {
            resource_type: resource_type.into(),
            resource_ref: resource_ref.into(),
            schema: schema.into(),
            transport: transport.into(),
            source_peer: source_peer.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Announcement {
    pub announcement_ref: String,
    pub peer: String,
    pub resource: Resource,
    pub signer: String,
    pub trust_root: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    pub inventory_ref: String,
    pub peer: String,
    pub resources: Vec<Resource>,
    pub delegates: Vec<Delegate>,
    pub signer: String,
    pub trust_root: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delegate {
    pub delegate_ref: String,
    pub resource_ref: String,
    pub capability: String,
    pub signer: String,
    pub trust_root: String,
    pub value: IoValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullPolicy {
    pub allowed_resource_types: Vec<String>,
    pub required_delegate_capability: Option<String>,
    pub delegate_trust_root: String,
    pub delegate_key: String,
    pub max_resources: usize,
    pub max_imports: usize,
}

impl PullPolicy {
    pub fn allow_all() -> Self {
        Self {
            allowed_resource_types: Vec::new(),
            required_delegate_capability: None,
            delegate_trust_root: String::new(),
            delegate_key: String::new(),
            max_resources: usize::MAX,
            max_imports: usize::MAX,
        }
    }

    pub fn allowed_types(allowed_resource_types: Vec<String>) -> Self {
        Self {
            allowed_resource_types,
            ..Self::allow_all()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pull {
    pub peer: String,
    pub imported_refs: Vec<String>,
    pub skipped_refs: Vec<String>,
    pub denied_refs: Vec<String>,
    pub receipt_value: IoValue,
}

#[derive(Debug, Clone, Copy)]
pub struct AnnounceResourceInput<'a> {
    pub peer: &'a str,
    pub resource: &'a Resource,
    pub signer: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub policy_refs: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct InventoryWithDelegatesInput<'a> {
    pub peer: &'a str,
    pub resources: &'a [Resource],
    pub delegates: &'a [Delegate],
    pub signer: &'a str,
    pub trust_root: &'a str,
    pub key: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct PullLedgerInventoryInput<'a> {
    pub source_root: &'a Path,
    pub dest_root: &'a Path,
    pub inventory_value: &'a IoValue,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub allowed_resource_types: &'a [String],
}

#[derive(Debug, Clone, Copy)]
pub struct PullLedgerInventoryPolicyInput<'a> {
    pub source_root: &'a Path,
    pub dest_root: &'a Path,
    pub inventory_value: &'a IoValue,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub policy: &'a PullPolicy,
}

#[derive(Debug, Clone, Copy)]
pub struct PullChunkManifestInput<'a> {
    pub iroh_root: &'a Path,
    pub dest_root: &'a Path,
    pub announcement_value: &'a IoValue,
    pub trust_root: &'a str,
    pub key: &'a str,
    pub peer: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub struct ReceiptValueInput<'a> {
    pub operation: &'a str,
    pub decision: &'a str,
    pub peer: &'a str,
    pub resources: &'a [Resource],
    pub imported_refs: &'a [String],
    pub skipped_refs: &'a [String],
    pub denied_refs: &'a [String],
}
