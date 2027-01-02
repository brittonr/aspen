mod receipt;

/// All request facts are durably bound before external dispatch. This contains
/// public claims and decision references only, never signing material.
pub struct Stage {
    pub operation_ref: String,
    pub bytes: Vec<u8>,
    pub claim_bytes: Vec<u8>,
    pub staged: molten_core::world_witness::StagedClaim,
    pub authentication_ref: String,
    pub authority_ref: String,
    pub witness_policy: molten_core::world_witness::WitnessPolicy,
}

impl Stage {
    pub fn prepare(input: &crate::Transition<'_>) -> molten_node_host::error::Result<Self> {
        let is_target_match = input.claim.claim_ref == input.plan.claim_ref
            && input.claim.claim.branch_id == input.plan.after.branch_id
            && input.claim.claim.successor_generation == input.plan.after.generation;
        let is_policy_match = input.claim.claim.successor_head == input.plan.after.head
            && input.claim.claim.policy_ref == input.plan.after.policy_ref
            && input.claim.claim.branch_class == input.plan.after.branch_class;
        let is_before_match = input.claim.claim.expected_generation
            == input.plan.before.as_ref().map_or(0, |state| state.generation)
            && input.claim.claim.expected_head.as_ref() == input.plan.before.as_ref().map(|state| &state.head);
        if !is_target_match || !is_policy_match || !is_before_match {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "witness transition substitutes claim facts",
            ));
        }
        let canonical = molten_world_head::canonical_tip_claim(&input.claim.claim)?;
        if canonical.bytes != input.claim.bytes || canonical.claim_ref != input.claim.claim_ref {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "witness requires actual canonical claim bytes",
            ));
        }
        let (_, after) = molten_world_head::canonical_tip_state(&input.plan.after)?;
        let before = input.plan.before.as_ref().map(molten_world_head::canonical_tip_state).transpose()?;
        let before_ref = before.as_ref().map_or("none", |(reference, _)| reference.as_str());
        let retained_ref = match &input.currentness.retained {
            molten_core::world_witness::RetainedWitnessState::Empty => "explicit-initial-enrollment".to_owned(),
            molten_core::world_witness::RetainedWitnessState::Missing => {
                return Err(molten_node_host::error::Failure::invalid_harness("missing retained witness state"));
            }
            molten_core::world_witness::RetainedWitnessState::Present(highest) => {
                molten_preserves_shell::content_ref_from_bytes(&crate::records::canonical_highest(highest)?)
            }
        };
        let bytes = molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(
            "molten-world-witness-stage-v1",
            vec![
                molten_preserves_shell::string(input.claim.claim_ref.as_str()),
                molten_preserves_shell::string(before_ref),
                molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(&after)),
                molten_preserves_shell::string(input.authentication_ref),
                molten_preserves_shell::string(input.authority_ref),
                molten_preserves_shell::string(input.currentness.selected_profile.as_str()),
                molten_preserves_shell::string(&input.plan.choregraph_after_identity),
                molten_preserves_shell::string(input.plan.choregraph_before_identity.as_deref().unwrap_or("none")),
                molten_preserves_shell::string(retained_ref),
                molten_preserves_shell::string(policy_identity(&input.currentness.policy)?),
                molten_preserves_shell::string(input.plan.currentness.as_str()),
            ],
        ))?;
        let operation_ref = molten_preserves_shell::content_ref_from_bytes(&bytes);
        debug_assert!(!bytes.is_empty());
        debug_assert!(!operation_ref.is_empty());
        Ok(Self {
            staged: molten_core::world_witness::StagedClaim {
                operation_id: operation_ref.clone(),
                transition: input.plan.clone(),
                selected_profile: input.currentness.selected_profile,
                retained: input.currentness.retained.clone(),
            },
            operation_ref,
            bytes,
            claim_bytes: canonical.bytes,
            authentication_ref: input.authentication_ref.to_owned(),
            authority_ref: input.authority_ref.to_owned(),
            witness_policy: input.currentness.policy.clone(),
        })
    }

    pub fn validate(&self) -> molten_node_host::error::Result<()> {
        let claim = molten_world_head::parse_canonical_tip_claim(&self.claim_bytes)?;
        let rebuilt = Self::prepare(&crate::Transition {
            claim: &claim,
            plan: &self.staged.transition,
            authentication_ref: &self.authentication_ref,
            authority_ref: &self.authority_ref,
            currentness: molten_core::world_witness::CurrentnessInput {
                selected_profile: self.staged.selected_profile,
                policy: self.witness_policy.clone(),
                operation_id: self.operation_ref.clone(),
                subject: molten_core::world_witness::subject(&self.staged),
                local_generation: self.staged.transition.before.as_ref().map_or(0, |state| state.generation),
                retained: self.staged.retained.clone(),
                observation: None,
                now: 0,
            },
        })?;
        if rebuilt.bytes != self.bytes || rebuilt.operation_ref != self.operation_ref || rebuilt.staged != self.staged {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "staged fields do not match canonical durable operation",
            ));
        }
        debug_assert_eq!(rebuilt.bytes, self.bytes);
        debug_assert_eq!(rebuilt.operation_ref, self.operation_ref);
        Ok(())
    }
}

pub fn policy_identity(policy: &molten_core::world_witness::WitnessPolicy) -> molten_node_host::error::Result<String> {
    let bytes = molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(
        "molten-world-witness-policy-v1",
        vec![
            molten_preserves_shell::string(policy.required_profile.as_str()),
            molten_preserves_shell::string(&policy.provider.provider_id),
            molten_preserves_shell::string(&policy.provider.contract_id),
            molten_preserves_shell::string(&policy.provider.source_revision),
            molten_preserves_shell::string(&policy.provider.license),
            molten_preserves_shell::sequence(
                policy.allowed_witnesses.iter().map(molten_preserves_shell::string).collect(),
            ),
            molten_preserves_shell::u64_value(u64::try_from(policy.minimum_quorum).map_err(crate::store::failure)?),
            molten_preserves_shell::u64_value(policy.maximum_age),
        ],
    ))?;
    Ok(molten_preserves_shell::content_ref_from_bytes(&bytes))
}
