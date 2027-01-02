mod complete;
mod finalize;
mod read;

const STAGES: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_witness_stages_v1");
const CLAIMS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_witness_claims_v1");
const RESERVATIONS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_witness_reservations_v1");
const HEADS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_heads_v1");
const RECONCILIATION: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_witness_reconciliation_v1");
const TRANSITIONS: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("world_head_transitions_v1");
const WORLD_WITNESS_RECEIPTS: redb::TableDefinition<&str, &[u8]> =
    redb::TableDefinition::new("world_witness_receipts_v1");

pub struct Database<'a> {
    heads: &'a mut molten_world_head::LocalTipLedger,
}

impl<'a> Database<'a> {
    pub fn new(heads: &'a mut molten_world_head::LocalTipLedger) -> molten_node_host::error::Result<Self> {
        let write = heads.database().begin_write().map_err(failure)?;
        for definition in [
            molten_world_head::store::WITNESS_HIGHEST,
            STAGES,
            CLAIMS,
            RESERVATIONS,
            RECONCILIATION,
            molten_world_head::store::WITNESS_REQUIRED,
            WORLD_WITNESS_RECEIPTS,
        ] {
            write.open_table(definition).map_err(failure)?;
        }
        write.commit().map_err(failure)?;
        Ok(Self { heads })
    }

    // r[impl molten.world_witness.finalization]
    pub fn stage(
        &mut self,
        stage: &super::Stage,
    ) -> molten_node_host::error::Result<molten_world_head::TipMutationOutcome> {
        stage.validate()?;
        let write = self.heads.database().begin_write().map_err(failure)?;
        if read::head(&write, stage.staged.transition.after.branch_id.as_str())? != stage.staged.transition.before {
            return Ok(molten_world_head::TipMutationOutcome::Stale);
        }
        {
            let mut stages = write.open_table(STAGES).map_err(failure)?;
            if let Some(existing) = redb::ReadableTable::get(&stages, stage.operation_ref.as_str()).map_err(failure)?
                && existing.value() != stage.bytes
            {
                return Err(failure("operation identity has different staged bytes"));
            }
            stages.insert(stage.operation_ref.as_str(), stage.bytes.as_slice()).map_err(failure)?;
            let mut claims = write.open_table(CLAIMS).map_err(failure)?;
            claims.insert(stage.operation_ref.as_str(), stage.claim_bytes.as_slice()).map_err(failure)?;
            let binding = super::recovery::binding::prepare(stage)?;
            let bytes = super::recovery::binding::canonical(&binding)?;
            write
                .open_table(RECONCILIATION)
                .map_err(failure)?
                .insert(stage.operation_ref.as_str(), bytes.as_slice())
                .map_err(failure)?;
            if stage.staged.selected_profile == molten_core::world_witness::AssuranceProfile::IndependentWitnessV1 {
                write
                    .open_table(molten_world_head::store::WITNESS_REQUIRED)
                    .map_err(failure)?
                    .insert(stage.staged.transition.after.branch_id.as_str(), stage.operation_ref.as_bytes())
                    .map_err(failure)?;
            }
        }
        debug_assert!(!stage.bytes.is_empty());
        debug_assert!(!stage.claim_bytes.is_empty());
        Ok(match write.commit() {
            Ok(()) => molten_world_head::TipMutationOutcome::Applied,
            Err(_) => molten_world_head::TipMutationOutcome::Uncertain,
        })
    }
}

pub struct FinalizeInput<'a> {
    pub stage: &'a super::Stage,
    pub claim: &'a molten_world_head::CanonicalTipClaim,
}

pub(crate) fn failure(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("world witness store: {error}"))
}
