impl super::Stage {
    pub(crate) fn receipt(
        &self,
        highest: Option<molten_core::world_witness::HighestWitnessState>,
        witness: crate::records::RoleDecision,
    ) -> molten_node_host::error::Result<crate::records::Receipt> {
        Ok(crate::records::Receipt {
            operation_id: self.operation_ref.clone(),
            claim_ref: self.staged.transition.claim_ref.clone(),
            authentication_ref: molten_core::world_head::WorldHeadAuthenticationDecisionRef::new(
                &self.authentication_ref,
            )
            .map_err(crate::store::failure)?,
            authority_ref: molten_core::world_head::WorldHeadAuthorityRef::new(&self.authority_ref)
                .map_err(crate::store::failure)?,
            profile: self.staged.selected_profile,
            authentication: crate::records::RoleDecision::Admitted,
            branch_authorization: crate::records::RoleDecision::Admitted,
            witness_currentness: witness,
            local_persistence: crate::records::PersistenceDecision::Committed,
            reconciliation: crate::records::ReconciliationDecision::NotRequired,
            highest,
            witness_grants_authority: false,
            non_claims: crate::records::required_non_claims(),
        })
    }
}
