//! Content-addressed puts: public entry points and the admission checks that run before any chunk
//! is written.

struct CapabilityPutBytesWithTransformsInput<'a> {
    root: &'a crate::blocks::CapabilityChunkRoot,
    object_kind: &'a str,
    bytes: &'a [u8],
    chunk_size_bytes: u64,
    metadata: &'a preserves::IOValue,
    policy_refs: &'a [String],
    transforms: &'a crate::blocks::ChunkTransforms,
}

pub fn put_bytes(
    root: &std::path::Path,
    object_kind: &str,
    bytes: &[u8],
    chunk_size_bytes: u64,
) -> crate::failures::Result<crate::blocks::ChunkPut> {
    let root = crate::blocks::open_capability_chunk_root(root)?;
    put_bytes_with_root(&root, object_kind, bytes, chunk_size_bytes)
}

pub fn put_bytes_with_root(
    root: &crate::blocks::CapabilityChunkRoot,
    object_kind: &str,
    bytes: &[u8],
    chunk_size_bytes: u64,
) -> crate::failures::Result<crate::blocks::ChunkPut> {
    let metadata = crate::codec::record("chunk-metadata-v1", vec![
        crate::codec::record("object-kind", vec![crate::codec::string(object_kind)]),
        crate::codec::record("policy", vec![crate::codec::string("public-local-fixture")]),
    ]);
    put_bytes_with_transforms_root(&CapabilityPutBytesWithTransformsInput {
        root,
        object_kind,
        bytes,
        chunk_size_bytes,
        metadata: &metadata,
        policy_refs: &[],
        transforms: &crate::blocks::ChunkTransforms::public_plaintext(),
    })
}

pub fn put_bytes_with_metadata(
    input: &crate::blocks::PutBytesWithMetadataInput<'_>,
) -> crate::failures::Result<crate::blocks::ChunkPut> {
    let root = crate::blocks::open_capability_chunk_root(input.root)?;
    put_bytes_with_transforms_root(&CapabilityPutBytesWithTransformsInput {
        root: &root,
        object_kind: input.object_kind,
        bytes: input.bytes,
        chunk_size_bytes: input.chunk_size_bytes,
        metadata: input.metadata,
        policy_refs: input.policy_refs,
        transforms: &crate::blocks::ChunkTransforms::public_plaintext(),
    })
}

struct Ready {
    chunk_size_bytes: usize,
    metadata_ref: String,
}

pub fn put_bytes_with_transforms(
    input: &crate::blocks::PutBytesWithTransformsInput<'_>,
) -> crate::failures::Result<crate::blocks::ChunkPut> {
    let root = crate::blocks::open_capability_chunk_root(input.root)?;
    put_bytes_with_transforms_root(&CapabilityPutBytesWithTransformsInput {
        root: &root,
        object_kind: input.object_kind,
        bytes: input.bytes,
        chunk_size_bytes: input.chunk_size_bytes,
        metadata: input.metadata,
        policy_refs: input.policy_refs,
        transforms: input.transforms,
    })
}

fn put_bytes_with_transforms_root(
    input: &CapabilityPutBytesWithTransformsInput<'_>,
) -> crate::failures::Result<crate::blocks::ChunkPut> {
    let ready = prepare_put(input)?;
    let written = crate::blocks::tree::local::writer::write_put_parts(
        input.root,
        input.bytes,
        ready.chunk_size_bytes,
        input.transforms,
    )?;
    debug_assert!(ready.chunk_size_bytes > 0);
    debug_assert!(!ready.metadata_ref.is_empty());
    crate::blocks::tree::local::writer::finish_put(crate::blocks::tree::local::writer::FinalizeInput {
        root: input.root,
        object_kind: input.object_kind,
        total_len: input.bytes.len() as u64,
        chunk_size_input_bytes: input.chunk_size_bytes,
        chunk_size_bytes: ready.chunk_size_bytes,
        transforms: input.transforms,
        metadata_ref: &ready.metadata_ref,
        policy_refs: input.policy_refs,
        written,
    })
}

fn prepare_put(input: &CapabilityPutBytesWithTransformsInput<'_>) -> crate::failures::Result<Ready> {
    crate::blocks::tree::layout::ensure_dirs(input.root)?;
    if input.object_kind.is_empty() {
        record_put_denial(input.root, "chunk store object kind must not be empty", vec![
            ("object-kind", "fail"),
            ("denial-receipt", "pass"),
        ])?;
        return Err(crate::failures::Failure::invalid_harness("chunk store object kind must not be empty"));
    }
    if input.chunk_size_bytes == 0 {
        record_put_denial(input.root, "fixed_v1 chunk size must be non-zero", vec![
            ("chunk-size", "fail"),
            ("denial-receipt", "pass"),
        ])?;
        return Err(crate::failures::Failure::invalid_harness("fixed_v1 chunk size must be non-zero"));
    }
    let chunk_size_bytes =
        match crate::blocks::tree::limits::chunk_size_to_usize(input.chunk_size_bytes, "fixed_v1 chunk size") {
            Ok(chunk_size_bytes) => chunk_size_bytes,
            Err(error) => {
                record_put_denial(input.root, error.to_string(), vec![
                    ("chunk-size", "fail"),
                    ("denial-receipt", "pass"),
                ])?;
                return Err(error);
            }
        };
    if let Err(error) = crate::blocks::tree::wire::policy::validate_put_transforms(input.transforms) {
        record_put_denial(input.root, error.to_string(), vec![
            ("confidentiality-policy", "fail"),
            ("transform-ordering", "fail"),
            ("deny-plaintext-hash-leakage", "pass"),
        ])?;
        return Err(error);
    }
    if let Err(error) = crate::blocks::tree::limits::validate_put_bounds(crate::blocks::tree::limits::PutBoundsInput {
        byte_len: input.bytes.len(),
        chunk_size_bytes,
        policy_ref_count: input.policy_refs.len(),
    }) {
        record_put_denial(input.root, error.to_string(), vec![
            ("resource-bounds", "fail"),
            ("denial-receipt", "pass"),
        ])?;
        return Err(error);
    }
    let metadata_ref = store_metadata(input.root, input.metadata)?;
    debug_assert!(!input.object_kind.is_empty());
    debug_assert!(chunk_size_bytes > 0);
    Ok(Ready {
        chunk_size_bytes,
        metadata_ref,
    })
}

/// Records a `manifest-create` denial receipt for a put rejected before any chunk is written.
fn record_put_denial(
    root: &crate::blocks::CapabilityChunkRoot,
    reason: impl Into<String>,
    checks: Vec<(&str, &str)>,
) -> crate::failures::Result<()> {
    let receipt_value =
        crate::blocks::tree::wire::outcome::denial_receipt_value("manifest-create", None, &[], reason, checks);
    crate::blocks::tree::registry::receipt(root, &receipt_value)
}

/// Writes the canonical metadata record once and returns its content ref.
fn store_metadata(
    root: &crate::blocks::CapabilityChunkRoot,
    metadata: &preserves::IOValue,
) -> crate::failures::Result<String> {
    let metadata_ref = crate::codec::canonical_hash(metadata)?;
    crate::blocks::tree::layout::write_immutable_bytes(
        &crate::blocks::tree::layout::ImmutableWrite {
            root,
            receipt_root: root,
            path: &crate::blocks::tree::layout::metadata_path(&metadata_ref)?,
            bytes: &crate::codec::canonical_bytes(metadata)?,
            expected_ref: &metadata_ref,
        },
        crate::codec::parse_canonical_bytes,
    )?;
    Ok(metadata_ref)
}
