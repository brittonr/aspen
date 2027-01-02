//! Canonical Preserves constructors for manifests, chunk refs, transforms, and shared record
//! helpers.

pub(in crate::blocks) struct ChunkManifestValueInput<'a> {
    pub(in crate::blocks) object_kind: &'a str,
    pub(in crate::blocks) total_len: u64,
    pub(in crate::blocks) chunk_size_bytes: u64,
    pub(in crate::blocks) transforms: &'a crate::blocks::ChunkTransforms,
    pub(in crate::blocks) metadata_ref: &'a str,
    pub(in crate::blocks) policy_refs: &'a [String],
    pub(in crate::blocks) chunks: &'a [preserves::IOValue],
    pub(in crate::blocks) root_ref: &'a str,
    pub(in crate::blocks) evidence_refs: &'a [String],
}

pub(in crate::blocks) fn manifest_value(input: &ChunkManifestValueInput<'_>) -> preserves::IOValue {
    crate::codec::record("chunk-manifest-v1", vec![
        crate::codec::string(crate::codec::CHUNK_MANIFEST_SCHEMA),
        crate::codec::record("object-kind", vec![crate::codec::string(input.object_kind)]),
        crate::codec::record("total-len", vec![crate::codec::u64_value(input.total_len)]),
        crate::codec::record("chunker", vec![crate::codec::string(crate::blocks::FIXED_V1_CHUNKER)]),
        crate::codec::record("chunk-size", vec![crate::codec::u64_value(input.chunk_size_bytes)]),
        crate::codec::record("transforms", vec![transforms_value(input.transforms)]),
        crate::codec::record("metadata-ref", vec![crate::codec::string(input.metadata_ref)]),
        crate::codec::record("policy-refs", vec![crate::codec::sequence(
            input.policy_refs.iter().map(crate::codec::string).collect(),
        )]),
        crate::codec::record("chunks", vec![crate::codec::sequence(input.chunks.to_vec())]),
        crate::codec::record("root-ref", vec![crate::codec::string(input.root_ref)]),
        crate::codec::record("evidence-refs", vec![crate::codec::sequence(
            input.evidence_refs.iter().map(crate::codec::string).collect(),
        )]),
    ])
}

pub(in crate::blocks) fn chunk_ref_value(
    chunk_ref: &str,
    length_bytes: u64,
    chunk_size_bytes: usize,
    transforms: &crate::blocks::ChunkTransforms,
) -> preserves::IOValue {
    crate::codec::record("chunk-ref-v1", vec![
        crate::codec::string(crate::codec::CHUNK_REF_SCHEMA),
        crate::codec::record("hash", vec![crate::codec::string(chunk_ref)]),
        crate::codec::record("length", vec![crate::codec::u64_value(length_bytes)]),
        crate::codec::record("domain", vec![crate::codec::string(crate::blocks::tree::integrity::chunk_domain(
            chunk_size_bytes,
        ))]),
        crate::codec::record("chunker", vec![crate::codec::string(crate::blocks::FIXED_V1_CHUNKER)]),
        crate::codec::record("transforms", vec![transforms_value(transforms)]),
        crate::codec::record("location-hints", vec![crate::codec::sequence(vec![crate::codec::record(
            "local-content-key",
            vec![crate::codec::string(
                crate::blocks::tree::layout::filename_for_ref(chunk_ref).unwrap_or_else(|_| "unsupported".to_string()),
            )],
        )])]),
        crate::codec::record("evidence-refs", vec![crate::codec::sequence(Vec::new())]),
    ])
}

pub(in crate::blocks) fn transforms_value(transforms: &crate::blocks::ChunkTransforms) -> preserves::IOValue {
    crate::codec::record("transforms-v1", vec![
        crate::codec::string(crate::blocks::tree::wire::CHUNK_TRANSFORMS_SCHEMA),
        crate::codec::record("compression", vec![crate::codec::string(&transforms.compression)]),
        crate::codec::record("encryption", vec![crate::codec::string(&transforms.encryption)]),
        crate::codec::record("ordering", vec![crate::codec::string(&transforms.ordering)]),
        crate::codec::record("confidentiality", vec![crate::codec::string(&transforms.confidentiality)]),
        crate::codec::record("protected-commitment", vec![
            transforms
                .protected_commitment_ref
                .as_ref()
                .map(crate::codec::string)
                .unwrap_or_else(|| crate::codec::record("none", vec![])),
        ]),
    ])
}

pub(in crate::blocks) fn chunk_root_ref(chunks: &[crate::blocks::ChunkRef]) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("chunk-root-v1", vec![
        crate::codec::string(crate::codec::CHUNK_ROOT_SCHEMA),
        crate::codec::record("chunker", vec![crate::codec::string(crate::blocks::FIXED_V1_CHUNKER)]),
        crate::codec::record("chunks", vec![crate::codec::sequence(
            chunks
                .iter()
                .map(|chunk| {
                    crate::codec::record("chunk", vec![
                        crate::codec::string(&chunk.chunk_ref),
                        crate::codec::u64_value(chunk.length_bytes),
                    ])
                })
                .collect(),
        )]),
    ]))
}

pub(in crate::blocks) fn string_sequence(values: &[String]) -> preserves::IOValue {
    crate::codec::sequence(values.iter().map(crate::codec::string).collect())
}

pub(in crate::blocks) struct CheckEntry<'a> {
    pub(in crate::blocks) name: &'a str,
    pub(in crate::blocks) status: &'a str,
}

pub(in crate::blocks) fn check_record(entry: CheckEntry<'_>) -> preserves::IOValue {
    crate::codec::record("check", vec![crate::codec::string(entry.name), crate::codec::string(entry.status)])
}
