#[path = "ops/write.rs"]
mod write;

pub(super) fn put(args: super::command::Put) -> molten::failures::Result<()> {
    write::put(args)
}

pub(super) fn get(args: super::command::Get) -> molten::failures::Result<()> {
    let get = molten::memo::get(&args.cache, &args.key_ref, &molten::memo::GetInput {
        current_policy_refs: args.current_policy_refs,
        current_policy_export_refs: Vec::new(),
        current_capability_refs: args.current_capability_refs,
        current_revocation_refs: args.current_revocation_refs,
        current_resource_refs: Vec::new(),
        current_handler_profile_ref: None,
        current_provenance_refs: Vec::new(),
        current_source_gate_refs: Vec::new(),
        current_retention_refs: Vec::new(),
        current_evidence_refs: Vec::new(),
        compatibility_refs: Vec::new(),
        semantic: args.semantic_enabled,
    })?;
    debug_assert!(!get.key.key_ref.is_empty(), "cache key ref must be non-empty");
    debug_assert!(!get.value.value_ref.is_empty(), "cache value ref must be non-empty");
    if let Some(output) = get.output.as_ref() {
        let text = molten::codec::to_text(output)?;
        if let Some(path) = args.out.as_ref() {
            crate::app::shared::io::write_file(path, &text)?;
        } else {
            println!("{text}");
        }
    } else if args.out.is_none() {
        println!("<none>");
    }
    crate::app::shared::io::emit_named_receipt(args.receipt_out.as_ref(), "eval cache receipt", &get.receipt_value)?;
    eprintln!(
        "cache get ok key={} value={} status={} tier={} cache={}",
        get.key.key_ref,
        get.value.value_ref,
        get.value.status,
        get.value.tier,
        args.cache.display()
    );
    Ok(())
}

pub(super) fn status(args: super::command::Status) -> molten::failures::Result<()> {
    let status = molten::memo::status(&args.cache)?;
    println!(
        "keys={} values={} tombstones={} receipts={} tiers[pure={},simulated={},policy-current={},trace-only={}] statuses[pass={},deny={},error={},trace-only={}]",
        status.keys,
        status.values,
        status.tombstones,
        status.receipts,
        status.pure,
        status.simulated,
        status.policy_current,
        status.trace_only_tier,
        status.pass,
        status.deny,
        status.error,
        status.trace_only_status
    );
    Ok(())
}

pub(super) fn list(args: super::command::List) -> molten::failures::Result<()> {
    for entry in molten::memo::list(&args.cache, &molten::memo::ListFilter {
        operation: args.operation,
        tier: args.tier,
        status: args.status,
        dependency_ref: args.dependency_ref,
        policy_ref: args.policy_ref,
        capability_ref: args.capability_ref,
        revocation_ref: args.revocation_ref,
        evidence_ref: args.evidence_ref,
    })? {
        println!(
            "{} {} {} {} tombstoned={}",
            entry.key_ref, entry.value_ref, entry.operation, entry.status, entry.tombstoned
        );
    }
    Ok(())
}

pub(super) fn show(args: super::command::Show) -> molten::failures::Result<()> {
    if let Ok(key) = molten::memo::read_key(&args.cache, &args.reference) {
        let text = molten::codec::to_text(&key.value)?;
        debug_assert!(!text.is_empty(), "encoded cache key must be non-empty");
        println!("{text}");
        return Ok(());
    }
    for entry in molten::memo::list(&args.cache, &molten::memo::ListFilter {
        operation: None,
        tier: None,
        status: None,
        dependency_ref: None,
        policy_ref: None,
        capability_ref: None,
        revocation_ref: None,
        evidence_ref: None,
    })? {
        if entry.value_ref == args.reference {
            let value = molten::memo::read_value(&args.cache, &entry.key_ref)?;
            println!("{}", molten::codec::to_text(&value.value)?);
            return Ok(());
        }
    }
    let receipt = molten::memo::read_receipt(&args.cache, &args.reference)?;
    let text = molten::codec::to_text(&receipt.value)?;
    debug_assert!(!text.is_empty(), "encoded cache receipt must be non-empty");
    println!("{text}");
    Ok(())
}

pub(super) fn invalidate(args: super::command::Invalidate) -> molten::failures::Result<()> {
    let invalidated = molten::memo::invalidate(&args.cache, &molten::memo::InvalidateInput {
        key_ref: args.key_ref,
        dependency_ref: args.dependency_ref,
        policy_ref: args.policy_ref,
        capability_ref: args.capability_ref,
        revocation_ref: args.revocation_ref,
        operation: args.operation,
        reason: args.reason,
        retention_evidence: args.retention.into_retention_evidence(),
        apply_refs: args.apply_refs,
    })?;
    debug_assert!(!invalidated.decision.is_empty(), "invalidation decision must be non-empty");
    debug_assert!(!args.cache.as_os_str().is_empty(), "cache directory path must be non-empty");
    crate::app::shared::io::emit_named_receipt(
        args.receipt_out.as_ref(),
        "eval cache receipt",
        &invalidated.receipt_value,
    )?;
    for key_ref in &invalidated.invalidated_key_refs {
        println!("{key_ref}");
    }
    eprintln!(
        "cache invalidate ok decision={} keys={} retention_receipts={} cache={}",
        invalidated.decision,
        invalidated.invalidated_key_refs.len(),
        invalidated.retention_receipt_refs.len(),
        args.cache.display()
    );
    Ok(())
}

pub(super) fn index_rebuild(args: super::command::IndexRebuild) -> molten::failures::Result<()> {
    let receipt = molten::memo::rebuild_index(&args.cache)?;
    crate::app::shared::io::emit_named_receipt(args.receipt_out.as_ref(), "eval cache receipt", &receipt)?;
    println!("cache index-rebuild ok cache={}", args.cache.display());
    Ok(())
}
