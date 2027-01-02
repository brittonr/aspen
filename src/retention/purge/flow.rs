/// Inputs to [`super::ErasureBarrierCoordinator::plan_cluster_unpin`].
#[derive(Debug, Clone, Copy)]
pub struct ClusterUnpinPlanInput<'a> {
    pub scope_id: &'a str,
    pub peers: &'a [String],
    pub authority_ref: &'a str,
}

/// Inputs to [`super::ErasureBarrierCoordinator::record_peer_unpinned`].
#[derive(Debug, Clone, Copy)]
pub struct PeerUnpinRecord<'a> {
    pub peer_id: &'a str,
    pub ciphertext_digest: &'a str,
}

impl super::ErasureBarrierCoordinator {
    /// Monotonically advance the cryptographic-erasure barrier for `scope_id`.
    ///
    /// Refuses generation regressions fail-closed and union-accumulates both
    /// `punctured_slots` and `erased_ciphertext_digests` so a forgotten digest
    /// or punctured key slot can never be reinstated.
    pub fn advance_barrier(
        &mut self,
        scope_id: &str,
        next_generation: u64,
        punctured_slots: &[u32],
        newly_erased_digests: &[String],
    ) -> crate::failures::Result<super::ErasureBarrierRecord> {
        super::validate_scope_id(scope_id)?;
        for digest in newly_erased_digests {
            crate::codec::validate_content_ref(digest)?;
        }

        let mut merged_slots = std::collections::BTreeSet::new();
        let mut merged_digests = std::collections::BTreeSet::new();
        if let Some(existing) = self.barriers.get(scope_id) {
            if next_generation < existing.eligibility_generation {
                return Err(crate::failures::Failure::invalid_harness(format!(
                    "erasure-barrier-generation-regression: scope={scope_id} current={} requested={next_generation}",
                    existing.eligibility_generation
                )));
            }
            merged_slots.extend(existing.punctured_slots.iter().copied());
            merged_digests.extend(existing.erased_ciphertext_digests.iter().cloned());
        }
        merged_slots.extend(punctured_slots.iter().copied());
        merged_digests.extend(newly_erased_digests.iter().cloned());

        if merged_slots.len() > super::MAX_BARRIER_ITEMS || merged_digests.len() > super::MAX_BARRIER_ITEMS {
            return Err(crate::failures::Failure::invalid_harness("erasure barrier item count exceeds safety bound"));
        }
        debug_assert!(merged_slots.len() <= super::MAX_BARRIER_ITEMS);
        debug_assert!(merged_digests.len() <= super::MAX_BARRIER_ITEMS);

        let value = crate::codec::record("retention-erasure-barrier-v1", vec![
            crate::codec::string(super::ERASURE_BARRIER_SCHEMA),
            crate::codec::record("scope", vec![crate::codec::string(scope_id)]),
            crate::codec::record("eligibility-generation", vec![crate::codec::u64_value(next_generation)]),
            crate::codec::record("punctured-slots", vec![crate::codec::sequence(
                merged_slots.iter().map(|slot| crate::codec::u64_value(u64::from(*slot))).collect(),
            )]),
            crate::codec::record("erased-ciphertext-digests", vec![crate::codec::sequence(
                merged_digests.iter().map(crate::codec::string).collect(),
            )]),
        ]);
        let barrier_ref = crate::codec::canonical_hash(&value)?;

        let record = super::ErasureBarrierRecord {
            scope_id: scope_id.to_owned(),
            eligibility_generation: next_generation,
            punctured_slots: merged_slots,
            erased_ciphertext_digests: merged_digests.clone(),
            barrier_ref,
            value,
        };
        self.all_erased_digests.extend(merged_digests);
        self.barriers.insert(scope_id.to_owned(), record.clone());
        Ok(record)
    }

    /// Generate a canonical cluster-wide unpin/purge plan across `peers` for all
    /// forgotten ciphertext digests recorded under `scope_id`.
    pub fn plan_cluster_unpin(
        &self,
        input: ClusterUnpinPlanInput<'_>,
    ) -> crate::failures::Result<super::ErasureClearancePlan> {
        let ClusterUnpinPlanInput {
            scope_id,
            peers,
            authority_ref,
        } = input;
        super::validate_scope_id(scope_id)?;
        crate::codec::validate_content_ref(authority_ref)?;
        if peers.is_empty() {
            return Err(crate::failures::Failure::invalid_harness(
                "cluster unpin clearance plan requires at least one peer",
            ));
        }
        let barrier = self.barriers.get(scope_id).ok_or_else(|| {
            crate::failures::Failure::invalid_harness(format!("no active erasure barrier exists for scope {scope_id}"))
        })?;
        let sorted_peers = collect_sorted_peers(peers)?;
        let unpin_targets = build_unpin_targets(scope_id, barrier, &sorted_peers)?;
        let value = encode_clearance_plan(
            ClearancePlanHeader {
                scope_id,
                authority_ref,
            },
            barrier,
            &unpin_targets,
        );
        let plan_ref = crate::codec::canonical_hash(&value)?;
        debug_assert!(!sorted_peers.is_empty());
        debug_assert!(!plan_ref.is_empty());

        Ok(super::ErasureClearancePlan {
            scope_id: scope_id.to_owned(),
            barrier_ref: barrier.barrier_ref.clone(),
            eligibility_generation: barrier.eligibility_generation,
            authority_ref: authority_ref.to_owned(),
            unpin_targets,
            plan_ref,
            value,
        })
    }

    /// Record that `peer_id` has completed unpinning & physical deletion of
    /// `ciphertext_digest`.
    pub fn record_peer_unpinned(&mut self, record: PeerUnpinRecord<'_>) -> crate::failures::Result<()> {
        let PeerUnpinRecord {
            peer_id,
            ciphertext_digest,
        } = record;
        if peer_id.trim().is_empty() {
            return Err(crate::failures::Failure::invalid_harness("peer id must be non-empty"));
        }
        crate::codec::validate_content_ref(ciphertext_digest)?;
        if !self.all_erased_digests.contains(ciphertext_digest) {
            return Err(crate::failures::Failure::invalid_harness(format!(
                "cannot record clearance for non-erased digest {ciphertext_digest}"
            )));
        }
        self.cleared_peer_digests.insert((peer_id.to_owned(), ciphertext_digest.to_owned()));
        Ok(())
    }

    /// True when every `(peer_id, ciphertext_digest)` target in `plan` has been
    /// recorded as unpinned and physically cleared.
    pub fn is_plan_cleared(&self, plan: &super::ErasureClearancePlan) -> bool {
        !plan.unpin_targets.is_empty()
            && plan.unpin_targets.iter().all(|target| {
                self.cleared_peer_digests.contains(&(target.peer_id.clone(), target.ciphertext_digest.clone()))
            })
    }
}

fn collect_sorted_peers(peers: &[String]) -> crate::failures::Result<std::collections::BTreeSet<String>> {
    let mut sorted_peers = std::collections::BTreeSet::new();
    for peer in peers {
        if peer.trim().is_empty() {
            return Err(crate::failures::Failure::invalid_harness("cluster unpin peer id must be non-empty"));
        }
        sorted_peers.insert(peer.clone());
    }
    Ok(sorted_peers)
}

fn build_unpin_targets(
    scope_id: &str,
    barrier: &super::ErasureBarrierRecord,
    sorted_peers: &std::collections::BTreeSet<String>,
) -> crate::failures::Result<Vec<super::ErasureUnpinTarget>> {
    const MAX_ERASURE_UNPIN_TARGETS: usize = 65_536;
    let target_count = sorted_peers.len().saturating_mul(barrier.erased_ciphertext_digests.len());
    if target_count > MAX_ERASURE_UNPIN_TARGETS {
        return Err(crate::failures::Failure::invalid_harness(format!(
            "cluster unpin clearance plan target count {target_count} exceeds bound {MAX_ERASURE_UNPIN_TARGETS}"
        )));
    }
    let mut unpin_targets = Vec::with_capacity(target_count);
    for peer_id in sorted_peers {
        for digest in &barrier.erased_ciphertext_digests {
            let tombstone_value = crate::codec::record("retention-erasure-tombstone-v1", vec![
                crate::codec::string(scope_id),
                crate::codec::string(peer_id),
                crate::codec::string(digest),
                crate::codec::u64_value(barrier.eligibility_generation),
                crate::codec::string(&barrier.barrier_ref),
            ]);
            let tombstone_ref = crate::codec::canonical_hash(&tombstone_value)?;
            unpin_targets.push(super::ErasureUnpinTarget {
                peer_id: peer_id.clone(),
                ciphertext_digest: digest.clone(),
                tombstone_ref,
            });
        }
    }
    unpin_targets.sort();
    debug_assert_eq!(unpin_targets.len(), target_count);
    debug_assert!(unpin_targets.len() <= MAX_ERASURE_UNPIN_TARGETS);
    Ok(unpin_targets)
}

struct ClearancePlanHeader<'a> {
    scope_id: &'a str,
    authority_ref: &'a str,
}

fn encode_clearance_plan(
    header: ClearancePlanHeader<'_>,
    barrier: &super::ErasureBarrierRecord,
    unpin_targets: &[super::ErasureUnpinTarget],
) -> preserves::IOValue {
    let target_values: Vec<_> = unpin_targets
        .iter()
        .map(|target| {
            crate::codec::record("unpin-target", vec![
                crate::codec::string(&target.peer_id),
                crate::codec::string(&target.ciphertext_digest),
                crate::codec::string(&target.tombstone_ref),
            ])
        })
        .collect();
    debug_assert_eq!(target_values.len(), unpin_targets.len());
    debug_assert!(!barrier.barrier_ref.is_empty());
    crate::codec::record("retention-erasure-clearance-plan-v1", vec![
        crate::codec::string(super::ERASURE_CLEARANCE_PLAN_SCHEMA),
        crate::codec::record("scope", vec![crate::codec::string(header.scope_id)]),
        crate::codec::record("barrier-ref", vec![crate::codec::string(&barrier.barrier_ref)]),
        crate::codec::record("eligibility-generation", vec![crate::codec::u64_value(barrier.eligibility_generation)]),
        crate::codec::record("authority-ref", vec![crate::codec::string(header.authority_ref)]),
        crate::codec::record("unpin-targets", vec![crate::codec::sequence(target_values)]),
    ])
}
