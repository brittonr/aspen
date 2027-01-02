//! Cell state aggregation and staleness classification for the fleet capability matrix.

pub(super) fn build_provenance_cell(
    entries: &[(&str, &crate::rising_tide::RisingTideReceipt)],
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
) -> super::MatrixCell {
    if entries.is_empty() {
        return super::MatrixCell {
            state: super::MatrixCellState::NotRecorded,
            receipt_blake3_refs: alloc::vec::Vec::new(),
            hosts: alloc::vec::Vec::new(),
            non_claims: alloc::vec::Vec::new(),
            stale_reasons: alloc::vec::Vec::new(),
        };
    }

    let max_reasons = entries.len().saturating_mul(3);
    let mut fresh_verified = alloc::vec::Vec::with_capacity(entries.len());
    let mut fresh_na = alloc::vec::Vec::with_capacity(entries.len());
    let mut stale_entries = alloc::vec::Vec::with_capacity(entries.len());
    let mut stale_reasons = alloc::vec::Vec::with_capacity(max_reasons);

    for &(id, receipt) in entries {
        let reasons = receipt_staleness_reasons(receipt, expected_repo_revs, expected_host_gens, now_unix_secs);
        if !reasons.is_empty() {
            stale_entries.push((id, receipt));
            for reason in reasons {
                if stale_reasons.len() < max_reasons {
                    stale_reasons.push(reason);
                }
            }
            continue;
        }
        match receipt.status {
            crate::rising_tide::RisingTideStatus::Verified => fresh_verified.push((id, receipt)),
            crate::rising_tide::RisingTideStatus::NotApplicable => fresh_na.push((id, receipt)),
            crate::rising_tide::RisingTideStatus::Failed => {
                stale_entries.push((id, receipt));
                if stale_reasons.len() < max_reasons {
                    stale_reasons.push(alloc::format!("host `{}` recorded status=failed", receipt.host));
                }
            }
        }
    }

    debug_assert!(!entries.is_empty());
    debug_assert!(stale_reasons.len() <= max_reasons);
    if !fresh_verified.is_empty() && stale_entries.is_empty() {
        return summarize_entries(super::MatrixCellState::Verified, &fresh_verified, alloc::vec::Vec::new());
    }
    if !fresh_verified.is_empty() {
        // Fresh verified receipt exists on at least one host, while another host is stale/failed.
        // Fail closed on mixed freshness by surfacing stale reasons and marking Stale.
        let mut combined = fresh_verified;
        combined.extend(stale_entries);
        return summarize_entries(super::MatrixCellState::Stale, &combined, stale_reasons);
    }
    if !fresh_na.is_empty() && stale_entries.is_empty() {
        return summarize_entries(super::MatrixCellState::NotApplicable, &fresh_na, alloc::vec::Vec::new());
    }
    let mut combined = stale_entries;
    combined.extend(fresh_na);
    summarize_entries(super::MatrixCellState::Stale, &combined, stale_reasons)
}

#[derive(Default)]
struct PromotionSummary {
    refs: alloc::collections::BTreeSet<alloc::string::String>,
    hosts: alloc::collections::BTreeSet<alloc::string::String>,
    non_claims: alloc::collections::BTreeSet<alloc::string::String>,
    stale_reasons: alloc::collections::BTreeSet<alloc::string::String>,
    has_any_recorded: bool,
    has_any_stale: bool,
    has_live_verified: bool,
    has_live_not_applicable: bool,
    has_unit_or_cassette_verified: bool,
}

impl PromotionSummary {
    fn fold_column(mut self, cell: &super::MatrixCell, is_live: bool) -> Self {
        if cell.state != super::MatrixCellState::NotRecorded {
            self.has_any_recorded = true;
        }
        if cell.state == super::MatrixCellState::Stale {
            self.has_any_stale = true;
            self.stale_reasons.extend(cell.stale_reasons.iter().cloned());
        }
        if is_live {
            if cell.state == super::MatrixCellState::Verified {
                self.has_live_verified = true;
            } else if cell.state == super::MatrixCellState::NotApplicable {
                self.has_live_not_applicable = true;
            }
            self.refs.extend(cell.receipt_blake3_refs.iter().cloned());
            self.hosts.extend(cell.hosts.iter().cloned());
            self.non_claims.extend(cell.non_claims.iter().cloned());
        } else if cell.state == super::MatrixCellState::Verified {
            self.has_unit_or_cassette_verified = true;
        }
        if cell.state == super::MatrixCellState::Stale {
            debug_assert!(self.has_any_stale);
        }
        if cell.state != super::MatrixCellState::NotRecorded {
            debug_assert!(self.has_any_recorded);
        }
        self
    }

    fn into_cell(mut self) -> super::MatrixCell {
        let state = match (
            self.has_any_recorded,
            self.has_any_stale,
            self.has_live_verified,
            self.has_live_not_applicable,
            self.has_unit_or_cassette_verified,
        ) {
            (false, _, _, _, _) => super::MatrixCellState::NotRecorded,
            (true, true, _, _, _) => super::MatrixCellState::Stale,
            (true, false, true, _, _) => super::MatrixCellState::Verified,
            (true, false, false, true, false) => super::MatrixCellState::NotApplicable,
            (true, false, false, _, true) => {
                self.non_claims.insert(alloc::string::String::from(
                    "unit/cassette provenance cannot substitute for VM/physical/cross-host promotion",
                ));
                super::MatrixCellState::NotRecorded
            }
            (true, false, false, false, false) => super::MatrixCellState::NotRecorded,
        };
        if !self.has_any_recorded {
            debug_assert_eq!(state, super::MatrixCellState::NotRecorded);
        }
        if self.has_any_stale {
            debug_assert_eq!(state, super::MatrixCellState::Stale);
        }
        super::MatrixCell {
            state,
            receipt_blake3_refs: self.refs.into_iter().collect(),
            hosts: self.hosts.into_iter().collect(),
            non_claims: self.non_claims.into_iter().collect(),
            stale_reasons: self.stale_reasons.into_iter().collect(),
        }
    }
}

pub(super) fn build_world_promotion_cell(
    cells: &alloc::collections::BTreeMap<super::MatrixColumn, super::MatrixCell>,
) -> super::MatrixCell {
    let live_columns = [
        super::MatrixColumn::DeterministicChaosControlVm,
        super::MatrixColumn::FreshPhysicalHost,
        super::MatrixColumn::CrossHostLive,
    ];
    let all_provenance = [
        super::MatrixColumn::LoopbackUnit,
        super::MatrixColumn::CassetteReplay,
        super::MatrixColumn::DeterministicChaosControlVm,
        super::MatrixColumn::FreshPhysicalHost,
        super::MatrixColumn::CrossHostLive,
    ];

    let mut summary = PromotionSummary::default();
    for col in all_provenance {
        if let Some(cell) = cells.get(&col) {
            summary = summary.fold_column(cell, live_columns.contains(&col));
        }
    }
    debug_assert_eq!(live_columns.len(), 3);
    debug_assert_eq!(all_provenance.len(), 5);
    summary.into_cell()
}

fn summarize_entries(
    state: super::MatrixCellState,
    entries: &[(&str, &crate::rising_tide::RisingTideReceipt)],
    stale_reasons: alloc::vec::Vec<alloc::string::String>,
) -> super::MatrixCell {
    let mut refs: alloc::collections::BTreeSet<&str> = alloc::collections::BTreeSet::new();
    let mut hosts = alloc::collections::BTreeSet::new();
    let mut non_claims = alloc::collections::BTreeSet::new();
    let mut dedup_stale = alloc::collections::BTreeSet::new();

    for &(id, receipt) in entries {
        refs.insert(id);
        hosts.insert(receipt.host.clone());
        for nc in &receipt.non_claims {
            non_claims.insert(nc.clone());
        }
    }
    for reason in stale_reasons {
        dedup_stale.insert(reason);
    }
    debug_assert!(refs.len() <= entries.len());
    debug_assert!(hosts.len() <= entries.len());
    super::MatrixCell {
        state,
        receipt_blake3_refs: refs.into_iter().map(alloc::string::String::from).collect(),
        hosts: hosts.into_iter().collect(),
        non_claims: non_claims.into_iter().collect(),
        stale_reasons: dedup_stale.into_iter().collect(),
    }
}

fn receipt_staleness_reasons(
    receipt: &crate::rising_tide::RisingTideReceipt,
    expected_repo_revs: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    expected_host_gens: &alloc::collections::BTreeMap<alloc::string::String, alloc::string::String>,
    now_unix_secs: u64,
) -> alloc::vec::Vec<alloc::string::String> {
    let mut reasons = alloc::vec::Vec::new();
    if let Some(expected_rev) = expected_repo_revs.get(&receipt.repo)
        && expected_rev != &receipt.git_rev
    {
        reasons.push(alloc::format!(
            "repo `{}` git_rev `{}` != expected `{expected_rev}`",
            receipt.repo,
            receipt.git_rev
        ));
    }
    if let Some(expected_gen) = expected_host_gens.get(&receipt.host)
        && expected_gen != &receipt.generation_blake3
    {
        reasons.push(alloc::format!(
            "host `{}` generation `{}` != expected `{expected_gen}`",
            receipt.host,
            receipt.generation_blake3
        ));
    }
    if receipt.is_ttl_expired(now_unix_secs) {
        reasons.push(alloc::format!(
            "host `{}` receipt TTL expired at {} (now={now_unix_secs})",
            receipt.host,
            receipt.recorded_at_unix_secs.saturating_add(receipt.ttl_secs)
        ));
    }
    debug_assert!(reasons.len() <= 3);
    if receipt.is_ttl_expired(now_unix_secs) {
        debug_assert!(!reasons.is_empty());
    }
    reasons
}
