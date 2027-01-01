pub type WorldMergePortError = crate::PortError;

pub trait WorldMergeObjectPort {
    fn load_root(
        &mut self,
        root: &molten_core::world_commit::WorldRootRef,
        maximum_bytes: u64,
    ) -> Result<Vec<u8>, WorldMergePortError>;

    fn persist_generated_root(
        &mut self,
        kind: molten_core::world_commit::RootKind,
        schema_ref: &molten_core::world_merge::WorldMergeSchemaRef,
        canonical_bytes: &[u8],
    ) -> Result<molten_core::world_commit::WorldRootRef, WorldMergePortError>;
}

pub trait WorldMergeMigrationPort {
    fn materialize_migration(
        &mut self,
        conversion: &molten_core::world_merge::AdmittedWorldMigration,
        source_bytes: &[u8],
    ) -> Result<molten_core::world_merge::WorldMigrationResult, WorldMergePortError>;
}

pub trait WorldMergeHandlerPort {
    fn load_handler(
        &mut self,
        profile: &molten_core::world_merge::WorldApplicationHandlerProfile,
    ) -> Result<Box<dyn molten_core::world_merge::WorldMergeHandler>, WorldMergePortError>;
}

pub trait WorldMergeAuthorityPort {
    fn recheck_merge_authority(
        &mut self,
        source_heads: &[molten_core::world_commit::WorldCommitRef],
        policy_ref: &molten_core::world_merge::WorldMergePolicyRef,
    ) -> Result<String, WorldMergePortError>;
}

pub trait WorldMergeConflictPort {
    fn persist_conflict(&mut self, conflict_ref: &str, canonical_bytes: &[u8]) -> Result<(), WorldMergePortError>;
}

pub trait WorldMergeCommitPort {
    fn publish_merge_commit(
        &mut self,
        base_head: &molten_core::world_commit::WorldCommitRef,
        source_heads: &[molten_core::world_commit::WorldCommitRef],
        roots: &[molten_core::world_commit::WorldRootRef],
    ) -> Result<molten_core::world_commit::WorldCommitRef, WorldMergePortError>;
}
