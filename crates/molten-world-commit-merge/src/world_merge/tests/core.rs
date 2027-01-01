use super::publication::*;
use super::*;

pub(super) fn reference(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}

pub(super) fn commit(label: &str) -> molten_core::world_commit::WorldCommitRef {
    molten_core::world_commit::WorldCommitRef::new(reference(label)).expect("commit ref")
}

pub(super) fn root(kind: molten_core::world_commit::RootKind, label: &str) -> molten_core::world_commit::WorldRootRef {
    molten_core::world_commit::WorldRootRef::parse(kind, reference(label)).expect("root ref")
}

pub(super) fn schema() -> WorldMergeSchemaRef {
    WorldMergeSchemaRef::new(reference("schema")).expect("schema ref")
}

#[derive(Default)]
pub(super) struct TestObjects {
    pub(super) persisted: Vec<molten_core::world_commit::WorldRootRef>,
    pub(super) fail: bool,
}

impl WorldMergeObjectPort for TestObjects {
    fn load_root(
        &mut self,
        _root: &molten_core::world_commit::WorldRootRef,
        _maximum_bytes: u64,
    ) -> std::result::Result<Vec<u8>, WorldMergePortError> {
        Ok(b"loaded-root".to_vec())
    }

    fn persist_generated_root(
        &mut self,
        kind: molten_core::world_commit::RootKind,
        _schema_ref: &WorldMergeSchemaRef,
        canonical_bytes: &[u8],
    ) -> std::result::Result<molten_core::world_commit::WorldRootRef, WorldMergePortError> {
        if self.fail {
            return Err(WorldMergePortError::new("persist", "injected failure"));
        }
        let root = molten_core::world_commit::WorldRootRef::parse(
            kind,
            molten_preserves_shell::content_ref_from_bytes(canonical_bytes),
        )
        .map_err(|error| WorldMergePortError::new("identity", format!("{error:?}")))?;
        self.persisted.push(root.clone());
        Ok(root)
    }
}

pub(super) struct TestMigrations;

impl WorldMergeMigrationPort for TestMigrations {
    fn materialize_migration(
        &mut self,
        _conversion: &AdmittedWorldMigration,
        _source_bytes: &[u8],
    ) -> std::result::Result<WorldMigrationResult, WorldMergePortError> {
        Err(WorldMergePortError::new("adapter", "unexpected migration in nonmigration fixture"))
    }
}

pub(super) struct TestHandlers;

impl WorldMergeHandlerPort for TestHandlers {
    fn load_handler(
        &mut self,
        _profile: &WorldApplicationHandlerProfile,
    ) -> std::result::Result<Box<dyn WorldMergeHandler>, WorldMergePortError> {
        Err(WorldMergePortError::new("handler", "no application handler is configured"))
    }
}

#[derive(Default)]
pub(super) struct TestConflicts {
    pub(super) records: Vec<String>,
}

impl WorldMergeConflictPort for TestConflicts {
    fn persist_conflict(
        &mut self,
        conflict_ref: &str,
        _canonical_bytes: &[u8],
    ) -> std::result::Result<(), WorldMergePortError> {
        self.records.push(conflict_ref.to_string());
        Ok(())
    }
}

pub(super) struct TestAuthority {
    pub(super) calls: usize,
}

impl WorldMergeAuthorityPort for TestAuthority {
    fn recheck_merge_authority(
        &mut self,
        _source_heads: &[molten_core::world_commit::WorldCommitRef],
        _policy_ref: &WorldMergePolicyRef,
    ) -> std::result::Result<String, WorldMergePortError> {
        self.calls = self.calls.saturating_add(1);
        Ok(reference("authority"))
    }
}

#[derive(Default)]
pub(super) struct TestCommits {
    pub(super) calls: usize,
    pub(super) observed_roots: Vec<molten_core::world_commit::WorldRootRef>,
}

impl WorldMergeCommitPort for TestCommits {
    fn publish_merge_commit(
        &mut self,
        _base_head: &molten_core::world_commit::WorldCommitRef,
        _source_heads: &[molten_core::world_commit::WorldCommitRef],
        roots: &[molten_core::world_commit::WorldRootRef],
    ) -> std::result::Result<molten_core::world_commit::WorldCommitRef, WorldMergePortError> {
        self.calls = self.calls.saturating_add(1);
        self.observed_roots = roots.to_vec();
        Ok(commit("merged"))
    }
}

#[test]
fn preparation_loads_root_bytes_before_pure_planning() {
    // r[verify molten.world_merge.handlers]
    let artifact = root(molten_core::world_commit::RootKind::Artifact, "artifact");
    let schema_ref = schema();
    let merge_value = WorldMergeValue {
        root: Some(artifact.clone()),
        schema_ref: Some(schema_ref),
        available: true,
        canonical_bytes: None,
        keyed_values: std::collections::BTreeMap::new(),
    };
    let profile = WorldMergeProfile {
        profile_ref: WorldMergeProfileRef::new(reference("profile")).expect("profile ref"),
        policy_ref: WorldMergePolicyRef::new(reference("policy")).expect("policy ref"),
        root_modes: std::collections::BTreeMap::from([(
            molten_core::world_commit::RootKind::Artifact,
            WorldMergeMode::AncestorReplacement,
        )]),
        migrations: std::collections::BTreeMap::new(),
        handlers: std::collections::BTreeMap::new(),
    };
    let request = WorldMergeRequest {
        base_head: commit("base"),
        source_heads: vec![commit("left"), commit("right")],
        common_ancestor_verified: true,
        common_ancestor_ambiguous: false,
        roots: vec![WorldMergeRootInput {
            kind: molten_core::world_commit::RootKind::Artifact,
            base: merge_value.clone(),
            left: WorldMergeValue {
                root: Some(root(molten_core::world_commit::RootKind::Artifact, "left-artifact")),
                ..merge_value.clone()
            },
            right: merge_value,
        }],
        profile,
        bounds: WorldMergeBounds::standard(),
    };
    let mut objects = TestObjects::default();
    let mut migrations = TestMigrations;
    let mut handlers = TestHandlers;

    let plan =
        prepare_world_merge_plan(&mut objects, &mut migrations, &mut handlers, &request).expect("prepared merge plan");

    assert!(matches!(
        &plan.outputs[0].output,
        WorldMergeOutput::Selected(selected) if selected == &root(molten_core::world_commit::RootKind::Artifact, "left-artifact")
    ));
}

#[test]
fn generated_roots_persist_before_one_causal_commit() {
    // r[verify molten.world_merge.result]
    let plan = plan_with_generated_output();
    let policy = WorldMergePolicyRef::new(reference("policy")).expect("policy ref");
    let mut objects = TestObjects::default();
    let mut conflicts = TestConflicts::default();
    let mut authority = TestAuthority { calls: 0 };
    let mut commits = TestCommits::default();

    let result = publish_world_merge(
        &mut objects,
        &mut conflicts,
        &mut authority,
        &mut commits,
        &WorldMergePublicationRequest {
            plan: &plan,
            policy_ref: &policy,
        },
    )
    .expect("publish merge");

    assert_eq!(objects.persisted.len(), 1);
    assert_eq!(commits.calls, 1);
    assert_eq!(authority.calls, 1);
    assert_eq!(commits.observed_roots, result.output_roots);
    assert_eq!(result.result_commit, Some(commit("merged")));
    assert!(result.conflicts.is_empty());
}
