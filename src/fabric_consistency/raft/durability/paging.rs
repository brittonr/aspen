//! Raft log mutations within the durable namespace's per-operation byte bound.
//!
//! A replica's AppendEntries batch is bounded by entry count, not by bytes, so a follower catching
//! up can receive more entries than one durable operation holds. The mutation is then written as
//! consecutive `raft-log-mutation-v1` records: the first carries the truncation, the rest append
//! after it, and recovery replays them exactly like the one mutation. Every page is buffered and
//! becomes durable with the executor's following log flush, which precedes any acknowledgement.

use super::*;

/// One `raft-log-mutation-v1` record: an optional truncation, then entries appended after it.
fn log_mutation(truncate_from: Option<u64>, entries: Vec<preserves::IOValue>) -> preserves::IOValue {
    let truncate = truncate_from.map_or_else(
        || crate::codec::record("none", Vec::new()),
        |index| crate::codec::record("some", vec![crate::codec::u64_value(index)]),
    );
    crate::codec::record("raft-log-mutation-v1", vec![truncate, crate::codec::sequence(entries)])
}

fn byte_len(bytes: &[u8]) -> crate::failures::Result<u64> {
    u64::try_from(bytes.len())
        .map_err(|_| crate::failures::Failure::invalid_harness("live Raft record length overflow"))
}

fn encoded_len(value: &preserves::IOValue) -> crate::failures::Result<u64> {
    byte_len(&crate::codec::canonical_bytes(value)?)
}

/// The canonical records of one log mutation. One record when it fits `max_bytes`; otherwise
/// consecutive pages of whole entries, each filled while it stays within `max_bytes`. An entry that
/// alone exceeds the bound gets a page of its own, which the durable adapter then denies.
// r[impl molten.fabric_consistency.live_service_ports]
pub(super) fn mutation_pages(
    truncate_from: Option<u64>,
    entries: &[ReplicatedEntry],
    max_bytes: u64,
) -> crate::failures::Result<Vec<Vec<u8>>> {
    let whole = crate::codec::canonical_bytes(&log_mutation(
        truncate_from,
        entries.iter().map(canonical::entry_value).collect(),
    ))?;
    if byte_len(&whole)? <= max_bytes {
        return Ok(vec![whole]);
    }
    // Packed Preserves compounds are end-delimited, with no length prefix, so a page's size is its
    // empty record's plus its entries'.
    let first_overhead = encoded_len(&log_mutation(truncate_from, Vec::new()))?;
    let appended_overhead = encoded_len(&log_mutation(None, Vec::new()))?;
    let values = entries.iter().map(canonical::entry_value).collect::<Vec<_>>();
    let sizes = values.iter().map(encoded_len).collect::<crate::failures::Result<Vec<_>>>()?;
    // A page starts at an entry that would push a non-empty page past the bound.
    let starts = sizes.iter().enumerate().scan(first_overhead, |page_bytes, (index, size)| {
        let is_start = index > 0 && page_bytes.saturating_add(*size) > max_bytes;
        if is_start {
            *page_bytes = appended_overhead;
        }
        *page_bytes = page_bytes.saturating_add(*size);
        Some(is_start.then_some(index))
    });
    let bounds = std::iter::once(0).chain(starts.flatten()).chain(std::iter::once(values.len())).collect::<Vec<_>>();
    debug_assert!(bounds.len() >= 2);
    debug_assert_eq!(bounds.last().copied(), Some(values.len()));
    bounds
        .windows(2)
        .map(|pair| {
            let (start, end) = match pair {
                [start, end] => (*start, *end),
                _ => return Err(crate::failures::Failure::invalid_harness("live Raft log page bounds are malformed")),
            };
            let page = values.get(start..end).unwrap_or_default().to_vec();
            let truncate = if start == 0 { truncate_from } else { None };
            crate::codec::canonical_bytes(&log_mutation(truncate, page))
        })
        .collect()
}

impl RedbReplicaPort {
    /// Append every page in order, or none: each page is first checked against the durable
    /// adapter's own append law on a preview of the namespace, so a page over the operation,
    /// record or namespace bound denies the mutation before anything is buffered.
    pub(super) fn append_pages(
        &mut self,
        pages: Vec<Vec<u8>>,
        durability: crate::fabric_durability::DurabilityLevel,
    ) -> crate::failures::Result<String> {
        if pages.len() == 1 {
            let page = pages.into_iter().next().unwrap_or_default();
            return self.append_bytes(page, durability);
        }
        let profile = &self.adapter.profile().profile;
        let mut preview = self.adapter.state().clone();
        for page in &pages {
            let request = append_request(&preview, page.clone(), durability)?;
            preview = crate::fabric_durability::append_log(profile, &preview, &request)
                .map_err(|issues| {
                    crate::failures::Failure::invalid_harness(format!("durable adapter append denied: {issues:?}"))
                })?
                .next;
        }
        let mut transition_refs = Vec::with_capacity(pages.len());
        for page in pages {
            transition_refs.push(crate::codec::string(&self.append_bytes(page, durability)?));
        }
        debug_assert!(!transition_refs.is_empty());
        debug_assert!(transition_refs.len() > 1);
        crate::codec::canonical_hash(&crate::codec::record("raft-log-mutation-pages-v1", transition_refs))
    }
}
