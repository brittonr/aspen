use super::*;

#[derive(Default)]
pub(super) struct Memory {
    pub(super) objects: std::collections::BTreeMap<molten_core::world_commit::WorldRootRef, Vec<u8>>,
    pub(super) commits: std::collections::BTreeMap<
        molten_core::world_commit::WorldCommitRef,
        Vec<molten_core::world_commit::WorldRootRef>,
    >,
    pub(super) heads: Vec<molten_core::world_commit::WorldCommitRef>,
    pub(super) parents: Vec<molten_core::world_commit::WorldCommitRef>,
    pub(super) events: Vec<&'static str>,
    pub(super) handler_calls: usize,
}

pub(super) struct MemoryPort(pub(super) std::rc::Rc<std::cell::RefCell<Memory>>);

pub(super) fn identity(bytes: &[u8]) -> String {
    molten_preserves_shell::content_ref_from_bytes(bytes)
}
pub(super) fn schema_ref(label: &str) -> WorldMergeSchemaRef {
    WorldMergeSchemaRef::new(identity(label.as_bytes())).expect("schema")
}
pub(super) fn head(label: &str) -> molten_core::world_commit::WorldCommitRef {
    molten_core::world_commit::WorldCommitRef::new(identity(label.as_bytes())).expect("head")
}
pub(super) fn stored_value(memory: &mut Memory, schema: &str, bytes: &[u8]) -> WorldMergeValue {
    let root = molten_core::world_commit::WorldRootRef::parse(
        molten_core::world_commit::RootKind::DurableState,
        identity(bytes),
    )
    .expect("root");
    memory.objects.insert(root.clone(), bytes.to_vec());
    WorldMergeValue {
        root: Some(root),
        schema_ref: Some(schema_ref(schema)),
        available: true,
        canonical_bytes: None,
        keyed_values: std::collections::BTreeMap::new(),
    }
}

pub(super) fn fixture() -> (WorldMergeRequest, std::rc::Rc<std::cell::RefCell<Memory>>) {
    let mut memory = Memory::default();
    let target = stored_value(&mut memory, "v2", b"modern-base");
    let source = stored_value(&mut memory, "v1", b"legacy-left");
    memory.heads = vec![head("left"), head("right")];
    let request = WorldMergeRequest {
        base_head: head("base"),
        source_heads: memory.heads.clone(),
        common_ancestor_verified: true,
        common_ancestor_ambiguous: false,
        roots: vec![WorldMergeRootInput {
            kind: molten_core::world_commit::RootKind::DurableState,
            base: target.clone(),
            left: source,
            right: target,
        }],
        profile: WorldMergeProfile {
            profile_ref: WorldMergeProfileRef::new(identity(b"profile")).expect("profile"),
            policy_ref: WorldMergePolicyRef::new(identity(b"policy")).expect("policy"),
            root_modes: std::collections::BTreeMap::from([(
                molten_core::world_commit::RootKind::DurableState,
                WorldMergeMode::AncestorReplacement,
            )]),
            migrations: std::collections::BTreeMap::from([(
                molten_core::world_commit::RootKind::DurableState,
                WorldMigrationBinding {
                    plan_ref: WorldMigrationPlanRef::new(identity(b"migration")).expect("migration"),
                    profile_id: "v1-to-v2".to_string(),
                    source_schema: schema_ref("v1"),
                    target_schema: schema_ref("v2"),
                    admitted: true,
                },
            )]),
            handlers: std::collections::BTreeMap::new(),
        },
        bounds: WorldMergeBounds::standard(),
    };
    (request, std::rc::Rc::new(std::cell::RefCell::new(memory)))
}

impl WorldMergeObjectPort for MemoryPort {
    fn load_root(
        &mut self,
        root: &molten_core::world_commit::WorldRootRef,
        _: u64,
    ) -> Result<Vec<u8>, WorldMergePortError> {
        self.0
            .borrow()
            .objects
            .get(root)
            .cloned()
            .ok_or_else(|| WorldMergePortError::new("load", "missing object"))
    }
    fn persist_generated_root(
        &mut self,
        kind: molten_core::world_commit::RootKind,
        _: &WorldMergeSchemaRef,
        bytes: &[u8],
    ) -> Result<molten_core::world_commit::WorldRootRef, WorldMergePortError> {
        let root = molten_core::world_commit::WorldRootRef::parse(kind, identity(bytes)).expect("persisted identity");
        let mut memory = self.0.borrow_mut();
        memory.objects.insert(root.clone(), bytes.to_vec());
        memory.events.push("persist");
        Ok(root)
    }
}
impl WorldMergeCommitPort for MemoryPort {
    fn publish_merge_commit(
        &mut self,
        base: &molten_core::world_commit::WorldCommitRef,
        sources: &[molten_core::world_commit::WorldCommitRef],
        roots: &[molten_core::world_commit::WorldRootRef],
    ) -> Result<molten_core::world_commit::WorldCommitRef, WorldMergePortError> {
        let mut memory = self.0.borrow_mut();
        for root in roots {
            assert!(memory.objects.contains_key(root), "commit preceded root persistence");
        }
        memory.parents = std::iter::once(base.clone()).chain(sources.iter().cloned()).collect();
        let commit = head("merged");
        memory.commits.insert(commit.clone(), roots.to_vec());
        memory.heads = vec![commit.clone()];
        memory.events.push("commit");
        Ok(commit)
    }
}
impl WorldMergeConflictPort for MemoryPort {
    fn persist_conflict(&mut self, _: &str, _: &[u8]) -> Result<(), WorldMergePortError> {
        panic!("migration scenario must not publish conflict artifacts")
    }
}
impl WorldMergeAuthorityPort for MemoryPort {
    fn recheck_merge_authority(
        &mut self,
        _: &[molten_core::world_commit::WorldCommitRef],
        _: &WorldMergePolicyRef,
    ) -> Result<String, WorldMergePortError> {
        self.0.borrow_mut().events.push("authority");
        Ok(identity(b"authority"))
    }
}
impl WorldMergeHandlerPort for MemoryPort {
    fn load_handler(
        &mut self,
        _: &WorldApplicationHandlerProfile,
    ) -> Result<Box<dyn WorldMergeHandler>, WorldMergePortError> {
        self.0.borrow_mut().handler_calls += 1;
        Err(WorldMergePortError::new("handler", "unexpected handler execution"))
    }
}

pub(super) struct MigrationAdapter {
    pub(super) case: &'static str,
    pub(super) calls: usize,
}
impl WorldMergeMigrationPort for MigrationAdapter {
    fn materialize_migration(
        &mut self,
        conversion: &AdmittedWorldMigration,
        source: &[u8],
    ) -> Result<WorldMigrationResult, WorldMergePortError> {
        self.calls += 1;
        assert_eq!(source, b"legacy-left", "adapter must receive original source bytes");
        if self.case == "adapter-failure" {
            return Err(WorldMergePortError::new("adapter", "injected failure"));
        }
        let mut result =
            WorldMigrationResult::new(conversion, b"modern-left".to_vec(), std::collections::BTreeMap::new())
                .map_err(|issue| WorldMergePortError::new("result", format!("{issue:?}")))?;
        match self.case {
            "empty" => result.canonical_bytes.clear(),
            "oversized" => {
                result.canonical_bytes = vec![0; usize::try_from(conversion.max_output_bytes()).expect("bound") + 1]
            }
            "wrong-target" => result.target_schema = schema_ref("wrong-target"),
            "substituted-content" => result.canonical_bytes = b"substitution".to_vec(),
            "stale-conversion" => result.conversion_ref = identity(b"stale"),
            "keyed-substitution" => {
                result.keyed_values.insert("injected".to_string(), b"value".to_vec());
            }
            "positive" => {}
            _ => panic!("unknown adapter case"),
        }
        Ok(result)
    }
}

pub(super) fn prepare_and_publish(
    request: &WorldMergeRequest,
    memory: &std::rc::Rc<std::cell::RefCell<Memory>>,
    adapter: &mut MigrationAdapter,
) -> bool {
    let prepared =
        prepare_world_merge_plan(&mut MemoryPort(memory.clone()), adapter, &mut MemoryPort(memory.clone()), request);
    if let Ok(plan) = prepared {
        publish_world_merge(
            &mut MemoryPort(memory.clone()),
            &mut MemoryPort(memory.clone()),
            &mut MemoryPort(memory.clone()),
            &mut MemoryPort(memory.clone()),
            &WorldMergePublicationRequest {
                plan: &plan,
                policy_ref: &request.profile.policy_ref,
            },
        )
        .expect("publish prepared plan");
        true
    } else {
        false
    }
}

pub(super) fn attach_schema_app_handler(request: &mut WorldMergeRequest) {
    let application = WorldApplicationHandlerProfile {
        handler_ref: WorldMergeHandlerRef::new(identity(b"app-handler")).expect("handler"),
        behavior_ref: WorldMergeHandlerRef::new(identity(b"app-behavior")).expect("behavior"),
        input_schema: schema_ref("app"),
        output_schema: schema_ref("app"),
        policy_ref: request.profile.policy_ref.clone(),
        max_output_bytes: request.bounds.max_value_bytes,
        pure: true,
    };
    request
        .profile
        .root_modes
        .insert(molten_core::world_commit::RootKind::Schema, WorldMergeMode::ApplicationHandler);
    request.profile.handlers.insert(molten_core::world_commit::RootKind::Schema, application);
    let app_value = WorldMergeValue {
        root: Some(
            molten_core::world_commit::WorldRootRef::parse(molten_core::world_commit::RootKind::Schema, identity(b"a"))
                .expect("app root"),
        ),
        schema_ref: Some(schema_ref("app")),
        available: true,
        canonical_bytes: Some(b"a".to_vec()),
        keyed_values: std::collections::BTreeMap::new(),
    };
    request.roots.push(WorldMergeRootInput {
        kind: molten_core::world_commit::RootKind::Schema,
        base: app_value.clone(),
        left: app_value.clone(),
        right: app_value,
    });
}
