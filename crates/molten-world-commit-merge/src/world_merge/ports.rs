pub type JoinPortError = crate::PortError;

pub trait WorldMergeObjectPort {
    fn load_root(
        &mut self,
        root: &molten_core::world_commit::RevisionRootRef,
        maximum_bytes: u64,
    ) -> Result<Vec<u8>, JoinPortError>;

    fn persist_generated_root(
        &mut self,
        kind: molten_core::world_commit::RootKind,
        schema_ref: &molten_core::world_merge::WorldMergeSchemaRef,
        canonical_bytes: &[u8],
    ) -> Result<molten_core::world_commit::RevisionRootRef, JoinPortError>;
}

pub trait WorldMergeMigrationPort {
    fn materialize_migration(
        &mut self,
        conversion: &molten_core::world_merge::AdmittedJoinEvolution,
        source_bytes: &[u8],
    ) -> Result<molten_core::world_merge::JoinEvolutionResult, JoinPortError>;
}

pub trait WorldMergeHandlerPort {
    fn load_handler(
        &mut self,
        profile: &molten_core::world_merge::JoinApplicationHandlerProfile,
    ) -> Result<Box<dyn molten_core::world_merge::WorldMergeHandler>, JoinPortError>;
}

pub trait WorldMergeAuthorityPort {
    fn recheck_merge_authority(
        &mut self,
        source_heads: &[molten_core::world_commit::WorldCommitRef],
        policy_ref: &molten_core::world_merge::WorldMergePolicyRef,
    ) -> Result<String, JoinPortError>;
}

pub trait WorldMergeConflictPort {
    fn persist_conflict(&mut self, conflict_ref: &str, canonical_bytes: &[u8]) -> Result<(), JoinPortError>;
}

pub trait WorldMergeCommitPort {
    fn publish_merge_commit(
        &mut self,
        base_head: &molten_core::world_commit::WorldCommitRef,
        source_heads: &[molten_core::world_commit::WorldCommitRef],
        roots: &[molten_core::world_commit::RevisionRootRef],
    ) -> Result<molten_core::world_commit::WorldCommitRef, JoinPortError>;
}
