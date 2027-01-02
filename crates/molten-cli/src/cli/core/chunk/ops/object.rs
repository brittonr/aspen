pub(super) fn put(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::Put {
        input,
        store,
        kind,
        chunk_size_bytes,
        manifest_out,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("put");
    };
    let bytes = crate::app::shared::io::read_bytes(&input)?;
    let put = molten::blocks::put_bytes(&store, &kind, &bytes, chunk_size_bytes)?;
    debug_assert!(!put.manifest_ref.is_empty(), "chunk put manifest ref must be non-empty");
    debug_assert!(!put.chunk_refs.is_empty() || bytes.is_empty(), "non-empty input must yield at least one chunk");
    if let Some(path) = manifest_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&put.manifest_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &put.receipt_value)?;
    println!(
        "chunk put ok manifest={} chunks={} bytes={} store={}",
        put.manifest_ref,
        put.chunk_refs.len(),
        put.total_len,
        store.display()
    );
    Ok(())
}

pub(super) fn verify(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::Verify {
        manifest_ref,
        store,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("verify");
    };
    let verified = molten::blocks::verify_manifest(&store, &manifest_ref)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &verified.receipt_value)?;
    println!(
        "chunk verify ok manifest={} chunks={} bytes={}",
        verified.manifest_ref,
        verified.chunk_refs.len(),
        verified.total_len
    );
    Ok(())
}

pub(super) fn read(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::Read {
        manifest_ref,
        store,
        out,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("read");
    };
    let read = molten::blocks::read_object(&store, &manifest_ref)?;
    crate::app::shared::io::write_bytes(&out, &read.bytes)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &read.receipt_value)?;
    println!("chunk read ok manifest={} bytes={} out={}", read.manifest_ref, read.bytes.len(), out.display());
    Ok(())
}

pub(super) fn range(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::Range {
        manifest_ref,
        store,
        offset_bytes,
        length_bytes,
        out,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("range");
    };
    let read = molten::blocks::range_read(&store, &manifest_ref, molten::blocks::ChunkByteRange {
        offset_bytes,
        length_bytes,
    })?;
    debug_assert_eq!(read.manifest_ref, manifest_ref, "range read must match requested manifest");
    debug_assert_eq!(read.offset_bytes, offset_bytes, "range read must preserve requested offset");
    crate::app::shared::io::write_bytes(&out, &read.bytes)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &read.receipt_value)?;
    println!(
        "chunk range ok manifest={} offset={} length={} out={}",
        read.manifest_ref,
        read.offset_bytes,
        read.length_bytes,
        out.display()
    );
    Ok(())
}

pub(super) fn sync(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::Sync {
        manifest_ref,
        from,
        store,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("sync");
    };
    let sync = molten::blocks::sync_missing_chunks(&from, &store, &manifest_ref)?;
    debug_assert_eq!(sync.manifest_ref, manifest_ref, "sync must match requested manifest");
    debug_assert!(sync.fetched_chunks.len() <= sync.missing_before.len(), "fetched chunks cannot exceed missing count");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &sync.receipt_value)?;
    println!(
        "chunk sync ok manifest={} missing_before={} fetched={}",
        sync.manifest_ref,
        sync.missing_before.len(),
        sync.fetched_chunks.len()
    );
    Ok(())
}

pub(super) fn iroh_publish(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::IrohPublish {
        manifest_ref,
        store,
        iroh_store,
        node,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("iroh publish");
    };
    let published = molten::blocks::publish_iroh_blobs(&store, &iroh_store, molten::blocks::IrohPublishRequest {
        manifest_ref: &manifest_ref,
        node: &node,
    })?;
    debug_assert_eq!(published.manifest_ref, manifest_ref, "iroh publish must match requested manifest");
    debug_assert!(!published.ticket.is_empty(), "iroh publish ticket must be non-empty");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &published.receipt_value)?;
    println!(
        "chunk iroh-publish ok manifest={} chunks={} ticket={} iroh_store={}",
        published.manifest_ref,
        published.chunk_blob_refs.len(),
        published.ticket,
        iroh_store.display()
    );
    Ok(())
}

pub(super) fn iroh_fetch(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::IrohFetch {
        ticket,
        iroh_store,
        store,
        expected_manifest_ref,
        peer,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("iroh fetch");
    };
    let fetched = molten::blocks::fetch_iroh_blobs(&iroh_store, &store, molten::blocks::IrohFetchRequest {
        ticket: &ticket,
        expected_manifest_ref: expected_manifest_ref.as_deref(),
        peer: &peer,
    })?;
    debug_assert!(!fetched.manifest_ref.is_empty(), "iroh fetch manifest ref must be non-empty");
    debug_assert!(fetched.fetched_chunks.len() <= fetched.missing_before.len(), "fetched chunks cannot exceed missing");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &fetched.receipt_value)?;
    println!(
        "chunk iroh-fetch ok manifest={} missing_before={} fetched={} store={}",
        fetched.manifest_ref,
        fetched.missing_before.len(),
        fetched.fetched_chunks.len(),
        store.display()
    );
    Ok(())
}

pub(super) fn gc(command: super::super::Top) -> super::Outcome<()> {
    let super::super::Top::Gc {
        store,
        dry_run,
        apply_refs,
        retention,
        receipt_out,
    } = command
    else {
        return super::wrong_handler("gc");
    };
    let retention_evidence = retention.into_retention_evidence();
    let gc = molten::blocks::gc(&store, molten::blocks::ChunkGcInput {
        dry_run,
        retention_evidence: &retention_evidence,
        apply_refs: &apply_refs,
    })?;
    debug_assert!(!gc.decision.is_empty(), "chunk gc decision must be non-empty");
    debug_assert_eq!(gc.dry_run, dry_run, "chunk gc result must preserve dry_run mode");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "chunk store receipt", &gc.receipt_value)?;
    println!(
        "chunk gc ok decision={} dry_run={} removed_manifests={} removed_chunks={} retention_receipts={}",
        gc.decision,
        gc.dry_run,
        gc.removed_manifests.len(),
        gc.removed_chunks.len(),
        gc.retention_receipt_refs.len()
    );
    Ok(())
}
