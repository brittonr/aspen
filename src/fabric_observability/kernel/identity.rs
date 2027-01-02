use super::*;

// r[impl linux_ebpf_observability.ordering]
// r[impl linux_ebpf_observability.projection]
pub fn canonical_ebpf_window_ref(window: &EbpfWindow) -> crate::failures::Result<String> {
    if window.records.len() > 65536 || validate_ebpf_binding(&window.binding).is_err() {
        return Err(crate::failures::Failure::invalid_harness("Linux window evidence bound denied"));
    }
    let mut records: Vec<_> = window.records.iter().collect();
    records.sort_unstable_by_key(|record| (record.stream, record.sequence));
    if records
        .windows(2)
        .any(|pair| pair[0].stream == pair[1].stream && pair[0].sequence == pair[1].sequence)
    {
        return Err(crate::failures::Failure::invalid_harness("Linux evidence duplicate source fact denied"));
    }
    debug_assert!(records.len() <= 65536);
    debug_assert!(
        records
            .windows(2)
            .all(|pair| (pair[0].stream, pair[0].sequence) < (pair[1].stream, pair[1].sequence))
    );
    let records = records
        .into_iter()
        .map(|record| {
            crate::codec::record("linux-ebpf-source-record-v1", vec![
                crate::codec::u64_value(u64::from(record.stream)),
                crate::codec::u64_value(record.sequence),
                crate::codec::u64_value(record.tick),
                crate::codec::string(record.signal.as_str()),
                crate::codec::u64_value(record.value),
            ])
        })
        .collect();
    crate::codec::canonical_hash(&crate::codec::record("linux-ebpf-window-evidence-v1", vec![
        binding_value(&window.binding),
        crate::codec::u64_value(window.generation),
        crate::codec::u64_value(window.start),
        crate::codec::u64_value(window.end),
        crate::codec::sequence(records),
        accounting_value(window.accounting.as_ref())?,
        crate::codec::bool_value(crate::codec::BooleanAtom::from(window.final_close_succeeded)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(window.cancelled)),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(window.cross_stream_total_order_claimed)),
    ]))
}

pub fn canonical_ebpf_binding_ref(binding: &EbpfBinding) -> crate::failures::Result<String> {
    validate_ebpf_binding(binding)
        .map_err(|_| crate::failures::Failure::invalid_harness("Linux upstream identity role denied"))?;
    crate::codec::canonical_hash(&binding_value(binding))
}

fn binding_value(binding: &EbpfBinding) -> preserves::IOValue {
    crate::codec::record("linux-ebpf-exact-binding-v1", vec![
        crate::codec::string(&binding.machine),
        crate::codec::string(&binding.generation),
        crate::codec::string(&binding.pack),
        crate::codec::string(&binding.program),
        crate::codec::string(&binding.object),
        crate::codec::string(&binding.kernel),
        crate::codec::string(&binding.btf),
        crate::codec::string(&binding.schema),
        crate::codec::string(&binding.scope),
        crate::codec::string(&binding.accounting),
        crate::codec::string(&binding.adapter),
    ])
}

fn accounting_value(accounting: Option<&EbpfAccounting>) -> crate::failures::Result<preserves::IOValue> {
    let accounting =
        accounting.ok_or_else(|| crate::failures::Failure::invalid_harness("Linux evidence accounting unavailable"))?;
    Ok(crate::codec::record("linux-ebpf-accounting-v1", vec![
        crate::codec::u64_value(accounting.attempts),
        crate::codec::u64_value(accounting.submitted),
        crate::codec::u64_value(accounting.producer_dropped),
        crate::codec::u64_value(accounting.consumer_dropped),
        crate::codec::u64_value(accounting.pending),
    ]))
}
