//! The lineage producer identity and the context refs bound into each link, including refs found in
//! details.

pub(super) fn lineage_producer() -> crate::failures::Result<crate::lineage::ChainProducer> {
    Ok(crate::lineage::ChainProducer::new(
        "molten-chunk-lineage",
        crate::codec::canonical_hash(&crate::codec::record("chunk-lineage-producer-key", vec![crate::codec::string(
            "molten",
        )]))?,
    ))
}

pub(super) fn lineage_context_refs(
    manifest: &crate::blocks::ChunkManifest,
    receipt: &crate::blocks::ChunkReceipt,
) -> crate::failures::Result<Vec<crate::lineage::ChainContextRef>> {
    let mut refs = vec![
        crate::lineage::ChainContextRef::new("manifest", manifest.manifest_ref.clone()),
        crate::lineage::ChainContextRef::new("chunk-root", manifest.root_ref.clone()),
        crate::lineage::ChainContextRef::new("metadata", manifest.metadata_ref.clone()),
        crate::lineage::ChainContextRef::new(
            "operation",
            crate::codec::canonical_hash(&crate::codec::record("chunk-lineage-operation", vec![
                crate::codec::string(&receipt.operation),
            ]))?,
        ),
    ];
    for chunk in &manifest.chunks {
        crate::bounded::push(
            &mut refs,
            crate::lineage::ChainContextRef::new("chunk", chunk.chunk_ref.clone()),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS,
            "chunk lineage context refs",
        )?;
    }
    for detail in &receipt.details {
        collect_detail_context_refs(DetailContextRefsInput {
            value: detail,
            refs: &mut refs,
        })?;
    }
    debug_assert!(refs.len() >= 4);
    debug_assert!(refs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS);
    Ok(refs)
}

struct DetailContextRefsInput<'a> {
    value: &'a preserves::IOValue,
    refs: &'a mut Vec<crate::lineage::ChainContextRef>,
}

fn collect_detail_context_refs(input: DetailContextRefsInput<'_>) -> crate::failures::Result<()> {
    let mut pending = Vec::with_capacity(1);
    crate::bounded::push(
        &mut pending,
        input.value.clone(),
        crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS,
        "chunk lineage detail scan values",
    )?;
    let refs = input.refs;
    while let Some(current) = pending.pop() {
        if let Some(text) = current.as_string() {
            collect_detail_context_refs_push_text(DetailTextInput {
                text: text.into_owned(),
                refs,
            })?;
            continue;
        }
        collect_detail_context_refs_push_children(DetailChildInput {
            value: &current,
            pending: &mut pending,
        })?;
    }
    debug_assert!(pending.is_empty());
    debug_assert!(refs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS);
    Ok(())
}

struct DetailTextInput<'a> {
    text: String,
    refs: &'a mut Vec<crate::lineage::ChainContextRef>,
}

fn collect_detail_context_refs_push_text(input: DetailTextInput<'_>) -> crate::failures::Result<()> {
    if crate::codec::validate_content_ref(&input.text).is_ok() {
        crate::bounded::push(
            input.refs,
            crate::lineage::ChainContextRef::new("detail-ref", input.text),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS,
            "chunk lineage detail refs",
        )?;
    } else if input.text.starts_with("iroh-local-chunk:") {
        crate::bounded::push(
            input.refs,
            crate::lineage::ChainContextRef::new(
                "ticket",
                crate::codec::canonical_hash(&crate::codec::record("iroh-ticket", vec![crate::codec::string(
                    input.text,
                )]))?,
            ),
            crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS,
            "chunk lineage detail refs",
        )?;
    }
    debug_assert!(input.refs.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS);
    debug_assert!(input.refs.iter().all(|ctx| !ctx.artifact_ref.is_empty()));
    Ok(())
}

struct DetailChildInput<'a> {
    value: &'a preserves::IOValue,
    pending: &'a mut Vec<preserves::IOValue>,
}

fn collect_detail_context_refs_push_children(input: DetailChildInput<'_>) -> crate::failures::Result<()> {
    if let Some(sequence) = input.value.collect_sequence() {
        for item in sequence.iter().rev() {
            collect_detail_context_refs_push_child(DetailPushInput {
                values: input.pending,
                value: crate::codec::value_to_iovalue(item),
            })?;
        }
        return Ok(());
    }
    match input.value.value_class() {
        preserves::ValueClass::Atomic(_) | preserves::ValueClass::Embedded => {}
        preserves::ValueClass::Compound(preserves::CompoundClass::Record)
        | preserves::ValueClass::Compound(preserves::CompoundClass::Sequence)
        | preserves::ValueClass::Compound(preserves::CompoundClass::Set) => {
            let mut children = Vec::new();
            for child in input.value.iter() {
                collect_detail_context_refs_push_child(DetailPushInput {
                    values: &mut children,
                    value: crate::codec::value_to_iovalue(&child),
                })?;
            }
            for child in children.into_iter().rev() {
                collect_detail_context_refs_push_child(DetailPushInput {
                    values: input.pending,
                    value: child,
                })?;
            }
        }
        preserves::ValueClass::Compound(preserves::CompoundClass::Dictionary) => {
            let mut children = Vec::new();
            for (key, value) in input.value.entries() {
                collect_detail_context_refs_push_child(DetailPushInput {
                    values: &mut children,
                    value: crate::codec::value_to_iovalue(&key),
                })?;
                collect_detail_context_refs_push_child(DetailPushInput {
                    values: &mut children,
                    value: crate::codec::value_to_iovalue(&value),
                })?;
            }
            for child in children.into_iter().rev() {
                collect_detail_context_refs_push_child(DetailPushInput {
                    values: input.pending,
                    value: child,
                })?;
            }
        }
    }
    debug_assert!(input.pending.len() <= crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS);
    debug_assert!(input.value.collect_sequence().is_none());
    Ok(())
}

struct DetailPushInput<'a> {
    values: &'a mut Vec<preserves::IOValue>,
    value: preserves::IOValue,
}

fn collect_detail_context_refs_push_child(input: DetailPushInput<'_>) -> crate::failures::Result<()> {
    crate::bounded::push(
        input.values,
        input.value,
        crate::blocks::tree::limits::MAX_CHUNK_STORE_CONTEXT_REFS,
        "chunk lineage detail scan values",
    )
}
