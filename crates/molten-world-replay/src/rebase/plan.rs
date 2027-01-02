/// Deterministic per-vat policy-rebase plan with content-addressed `plan_digest`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuleRecutSchedule {
    pub old_policy_tree_hash: String,
    pub new_policy_tree_hash: String,
    pub decisions: Vec<super::surface::VatRecutDecision>,
    pub early_cutoff_count: usize,
    pub replay_required_count: usize,
    pub plan_digest: String,
}

impl RuleRecutSchedule {
    /// Plan per-vat early cutoff vs selective replay across `old_policy_tree_hash ->
    /// new_policy_tree_hash`.
    pub fn plan(
        old_policy_tree_hash: impl Into<String>,
        new_policy_tree_hash: impl Into<String>,
        baselines: &[super::surface::VatBaselineState],
        target_surfaces: &[super::surface::VatCapabilityFootprintDigest],
    ) -> Result<Self, super::error::RuleRecutFailure> {
        let old_policy_tree_hash = old_policy_tree_hash.into();
        let new_policy_tree_hash = new_policy_tree_hash.into();
        super::digest::validate_blake3_hex(super::digest::HexField {
            field: "old_policy_tree_hash",
            value: &old_policy_tree_hash,
        })?;
        super::digest::validate_blake3_hex(super::digest::HexField {
            field: "new_policy_tree_hash",
            value: &new_policy_tree_hash,
        })?;

        let baseline_map = index_baselines(&old_policy_tree_hash, baselines)?;
        let target_map = index_target_surfaces(&new_policy_tree_hash, target_surfaces)?;
        let (decisions, early_cutoff_count, replay_required_count) = build_decisions(&baseline_map, target_map);

        let plan_digest = super::digest::compute_plan_hash(super::digest::PlanHashInput {
            old_policy_tree_hash: &old_policy_tree_hash,
            new_policy_tree_hash: &new_policy_tree_hash,
            decisions: &decisions,
            early_cutoff_count,
            replay_required_count,
        })?;

        debug_assert_eq!(early_cutoff_count.saturating_add(replay_required_count), decisions.len());
        debug_assert_eq!(plan_digest.len(), super::BLAKE3_HEX_LEN);
        Ok(Self {
            old_policy_tree_hash,
            new_policy_tree_hash,
            decisions,
            early_cutoff_count,
            replay_required_count,
            plan_digest,
        })
    }

    /// Look up the rebase decision for a specific vat.
    #[must_use]
    pub fn decision_for_vat(&self, vat_id: &str) -> Option<&super::surface::VatRecutDecision> {
        self.decisions.iter().find(|decision| decision.vat_id() == vat_id)
    }

    /// Return the sorted vat IDs that require effect-log replay.
    #[must_use]
    pub fn vats_requiring_replay(&self) -> Vec<&str> {
        self.decisions
            .iter()
            .filter(|decision| !decision.is_early_cutoff())
            .map(super::surface::VatRecutDecision::vat_id)
            .collect()
    }

    /// Return the sorted vat IDs that hit BLAKE3 early cutoff.
    #[must_use]
    pub fn vats_hitting_early_cutoff(&self) -> Vec<&str> {
        self.decisions
            .iter()
            .filter(|decision| decision.is_early_cutoff())
            .map(super::surface::VatRecutDecision::vat_id)
            .collect()
    }

    /// Fail-closed verification of all digests, counts, ordering, and `plan_digest`.
    pub fn verify(&self) -> Result<(), super::error::RuleRecutFailure> {
        for (field, value) in [
            ("old_policy_tree_hash", self.old_policy_tree_hash.as_str()),
            ("new_policy_tree_hash", self.new_policy_tree_hash.as_str()),
            ("plan_digest", self.plan_digest.as_str()),
        ] {
            super::digest::validate_blake3_hex(super::digest::HexField { field, value })?;
        }
        let (cutoff_count, replay_count) = verify_decisions(&self.decisions)?;
        if cutoff_count != self.early_cutoff_count || replay_count != self.replay_required_count {
            return Err(super::error::RuleRecutFailure::PlanCountMismatch);
        }
        let recomputed = super::digest::compute_plan_hash(super::digest::PlanHashInput {
            old_policy_tree_hash: &self.old_policy_tree_hash,
            new_policy_tree_hash: &self.new_policy_tree_hash,
            decisions: &self.decisions,
            early_cutoff_count: self.early_cutoff_count,
            replay_required_count: self.replay_required_count,
        })?;
        if self.plan_digest != recomputed {
            return Err(super::error::RuleRecutFailure::PlanDigestMismatch {
                expected: self.plan_digest.clone(),
                actual: recomputed,
            });
        }
        debug_assert_eq!(cutoff_count, self.early_cutoff_count);
        debug_assert_eq!(self.plan_digest, recomputed);
        Ok(())
    }
}

fn verify_decisions(
    decisions: &[super::surface::VatRecutDecision],
) -> Result<(usize, usize), super::error::RuleRecutFailure> {
    let mut previous_vat: Option<&str> = None;
    let mut cutoff_count = 0usize;
    let mut replay_count = 0usize;
    for decision in decisions {
        let vat_id = decision.vat_id();
        super::digest::validate_vat_id(vat_id)?;
        if previous_vat.is_some_and(|prev| prev >= vat_id) {
            return Err(super::error::RuleRecutFailure::UnsortedDecisions);
        }
        previous_vat = Some(vat_id);
        match decision {
            super::surface::VatRecutDecision::SkipEarlyCutoff {
                surface_digest,
                reused_final_state_hash,
                ..
            } => {
                super::digest::validate_blake3_hex(super::digest::HexField {
                    field: "surface_digest",
                    value: surface_digest,
                })?;
                super::digest::validate_blake3_hex(super::digest::HexField {
                    field: "reused_final_state_hash",
                    value: reused_final_state_hash,
                })?;
                cutoff_count = cutoff_count.saturating_add(1);
            }
            super::surface::VatRecutDecision::ReplayRequired {
                old_surface_digest,
                new_surface_digest,
                ..
            } => {
                if let Some(old_digest) = old_surface_digest {
                    super::digest::validate_blake3_hex(super::digest::HexField {
                        field: "old_surface_digest",
                        value: old_digest,
                    })?;
                }
                super::digest::validate_blake3_hex(super::digest::HexField {
                    field: "new_surface_digest",
                    value: new_surface_digest,
                })?;
                replay_count = replay_count.saturating_add(1);
            }
        }
    }
    debug_assert_eq!(cutoff_count.saturating_add(replay_count), decisions.len());
    debug_assert!(decisions.is_empty() || previous_vat.is_some());
    Ok((cutoff_count, replay_count))
}

fn index_baselines<'a>(
    old_policy_tree_hash: &str,
    baselines: &'a [super::surface::VatBaselineState],
) -> Result<std::collections::BTreeMap<&'a str, &'a super::surface::VatBaselineState>, super::error::RuleRecutFailure> {
    if baselines.len() > super::MAX_REBASE_VATS {
        return Err(super::error::RuleRecutFailure::VatLimitExceeded {
            count: baselines.len(),
            max: super::MAX_REBASE_VATS,
        });
    }
    let mut map = std::collections::BTreeMap::new();
    for baseline in baselines {
        baseline.validate()?;
        if baseline.surface.policy_tree_hash != old_policy_tree_hash {
            return Err(super::error::RuleRecutFailure::VatPolicyHashMismatch {
                vat_id: baseline.vat_id.clone(),
                expected: old_policy_tree_hash.to_owned(),
                actual: baseline.surface.policy_tree_hash.clone(),
            });
        }
        if map.insert(baseline.vat_id.as_str(), baseline).is_some() {
            return Err(super::error::RuleRecutFailure::DuplicateVatId {
                vat_id: baseline.vat_id.clone(),
            });
        }
    }
    debug_assert_eq!(map.len(), baselines.len());
    debug_assert!(map.len() <= super::MAX_REBASE_VATS);
    Ok(map)
}

fn index_target_surfaces<'a>(
    new_policy_tree_hash: &str,
    target_surfaces: &'a [super::surface::VatCapabilityFootprintDigest],
) -> Result<
    std::collections::BTreeMap<&'a str, &'a super::surface::VatCapabilityFootprintDigest>,
    super::error::RuleRecutFailure,
> {
    if target_surfaces.len() > super::MAX_REBASE_VATS {
        return Err(super::error::RuleRecutFailure::VatLimitExceeded {
            count: target_surfaces.len(),
            max: super::MAX_REBASE_VATS,
        });
    }
    let mut map = std::collections::BTreeMap::new();
    for surface in target_surfaces {
        surface.validate()?;
        if surface.policy_tree_hash != new_policy_tree_hash {
            return Err(super::error::RuleRecutFailure::VatPolicyHashMismatch {
                vat_id: surface.vat_id.clone(),
                expected: new_policy_tree_hash.to_owned(),
                actual: surface.policy_tree_hash.clone(),
            });
        }
        if map.insert(surface.vat_id.as_str(), surface).is_some() {
            return Err(super::error::RuleRecutFailure::DuplicateVatId {
                vat_id: surface.vat_id.clone(),
            });
        }
    }
    debug_assert_eq!(map.len(), target_surfaces.len());
    debug_assert!(map.len() <= super::MAX_REBASE_VATS);
    Ok(map)
}

fn build_decisions(
    baseline_map: &std::collections::BTreeMap<&str, &super::surface::VatBaselineState>,
    target_map: std::collections::BTreeMap<&str, &super::surface::VatCapabilityFootprintDigest>,
) -> (Vec<super::surface::VatRecutDecision>, usize, usize) {
    let mut decisions = Vec::with_capacity(target_map.len());
    let mut early_cutoff_count = 0usize;
    let mut replay_required_count = 0usize;
    for (vat_id, target) in target_map {
        match baseline_map.get(vat_id) {
            Some(baseline) if baseline.surface.surface_digest == target.surface_digest => {
                early_cutoff_count = early_cutoff_count.saturating_add(1);
                decisions.push(super::surface::VatRecutDecision::SkipEarlyCutoff {
                    vat_id: target.vat_id.clone(),
                    surface_digest: target.surface_digest.clone(),
                    reused_final_state_hash: baseline.final_state_hash.clone(),
                });
            }
            Some(baseline) => {
                replay_required_count = replay_required_count.saturating_add(1);
                decisions.push(super::surface::VatRecutDecision::ReplayRequired {
                    vat_id: target.vat_id.clone(),
                    old_surface_digest: Some(baseline.surface.surface_digest.clone()),
                    new_surface_digest: target.surface_digest.clone(),
                    reason: super::surface::VatPlaybackReason::CapabilitySurfaceChanged,
                });
            }
            None => {
                replay_required_count = replay_required_count.saturating_add(1);
                decisions.push(super::surface::VatRecutDecision::ReplayRequired {
                    vat_id: target.vat_id.clone(),
                    old_surface_digest: None,
                    new_surface_digest: target.surface_digest.clone(),
                    reason: super::surface::VatPlaybackReason::NewVatWithoutBaseline,
                });
            }
        }
    }
    debug_assert_eq!(early_cutoff_count.saturating_add(replay_required_count), decisions.len());
    debug_assert!(decisions.windows(2).all(|pair| pair[0].vat_id() < pair[1].vat_id()));
    (decisions, early_cutoff_count, replay_required_count)
}
