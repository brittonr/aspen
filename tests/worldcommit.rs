#![feature(register_tool)]
#![register_tool(tigerstyle)]
#![allow(
    tigerstyle::non_trait_imports,
    reason = "the integration fixture composes published world-commit ports and DTOs explicitly"
)]
use std::collections::BTreeMap;

use molten::world_commit::*;
use molten_core::world_commit::*;
use molten_node_host::node_state::NamespaceKind;
use molten_node_host::node_state::Scope;
const INITIAL_REVISION: u64 = 1;
const DRIFTED_REVISION: u64 = 2;
#[derive(Debug, Default)]
struct Roots(BTreeMap<RootKind, ObservedRootMaterial>);
impl WorldRootObservationPort for Roots {
    fn observe_root(&mut self, kind: RootKind) -> std::result::Result<ObservedRootMaterial, WorldCommitPortError> {
        self.0
            .get(&kind)
            .cloned()
            .ok_or_else(|| WorldCommitPortError::new("missing-recorded-root", kind.as_str()))
    }
}
#[derive(Debug, Default)]
struct Store {
    roots: BTreeMap<String, Vec<u8>>,
    commits: BTreeMap<String, Vec<u8>>,
    mutations: Vec<String>,
    outcome: Option<PublicationOutcome>,
}
impl WorldImmutableObjectPort for Store {
    fn contains_root(&self, root: &WorldRootRef) -> std::result::Result<bool, WorldCommitPortError> {
        Ok(self.roots.contains_key(root.as_str()))
    }
    fn persist_root(&mut self, root: &WorldRootRef, bytes: &[u8]) -> std::result::Result<(), WorldCommitPortError> {
        self.roots.insert(root.as_str().to_string(), bytes.to_vec());
        self.mutations.push(format!("root:{}", root.kind().as_str()));
        Ok(())
    }
    fn read_root(&self, root: &WorldRootRef) -> std::result::Result<Vec<u8>, WorldCommitPortError> {
        self.roots
            .get(root.as_str())
            .cloned()
            .ok_or_else(|| WorldCommitPortError::new("missing-root", root.kind().as_str()))
    }
}
impl WorldCommitPublicationPort for Store {
    fn publish_commit(
        &mut self,
        commit_ref: &WorldCommitRef,
        bytes: &[u8],
    ) -> std::result::Result<PublicationOutcome, WorldCommitPortError> {
        let outcome = self.outcome.unwrap_or(PublicationOutcome::Published);
        if outcome.is_success() {
            self.commits.insert(commit_ref.as_str().to_string(), bytes.to_vec());
            self.mutations.push("commit".to_string());
        }
        Ok(outcome)
    }

    fn read_commit(&self, commit_ref: &WorldCommitRef) -> std::result::Result<Vec<u8>, WorldCommitPortError> {
        self.commits
            .get(commit_ref.as_str())
            .cloned()
            .ok_or_else(|| WorldCommitPortError::new("missing-commit", commit_ref.as_str()))
    }
}
#[derive(Debug, Default)]
struct Revisions(BTreeMap<String, RevisionRecheck>);
impl WorldRevisionRecheckPort for Revisions {
    fn recheck_revision(
        &mut self,
        fence: &RevisionFence,
    ) -> std::result::Result<RevisionRecheck, WorldCommitPortError> {
        self.0
            .get(&fence.source_id)
            .cloned()
            .ok_or_else(|| WorldCommitPortError::new("missing-recheck", &fence.source_id))
    }
}
#[derive(Debug, Default)]
struct Restore(Vec<RestoreStep>);
impl WorldRestorePort for Restore {
    fn execute_restore_step(
        &mut self,
        step: &RestoreStep,
    ) -> std::result::Result<RestoreStepOutcome, WorldCommitPortError> {
        self.0.push(step.clone());
        Ok(RestoreStepOutcome {
            step: step.clone(),
            evidence_ref: fixture_ref(step.kind.as_str()),
        })
    }
}
fn fixture_ref(label: &str) -> String {
    format!("blake3:{}", blake3::hash(label.as_bytes()).to_hex())
}
fn bounds() -> WorldCommitBounds {
    WorldCommitBounds {
        max_parents: MAX_WORLD_COMMIT_PARENTS,
        max_roots: MAX_WORLD_COMMIT_ROOTS,
        max_revision_fences: MAX_WORLD_COMMIT_REVISION_FENCES,
        max_closure_objects: MAX_WORLD_COMMIT_CLOSURE_OBJECTS,
    }
}
type TestResult<T = ()> = Result<T, String>;

fn ok<T, E: std::fmt::Debug>(context: &str, result: Result<T, E>) -> TestResult<T> {
    result.map_err(|err| format!("{context}: {err:?}"))
}

fn commit_ref(label: &str) -> TestResult<WorldCommitRef> {
    ok(label, WorldCommitRef::new(fixture_ref(label)))
}

fn root_observations(roots: &[WorldRootRef]) -> Vec<RootClosureObservation> {
    roots
        .iter()
        .cloned()
        .map(|root| RootClosureObservation {
            root,
            object_present: true,
            identity_matches: true,
            schema_matches: true,
        })
        .collect()
}

fn inputs() -> TestResult<(CaptureShellInput, Roots, Revisions)> {
    let profile = SnapshotProfile {
        kind: SnapshotProfileKind::Logical,
        profile_ref: ok("profile ref", SnapshotProfileRef::new(fixture_ref("profile")))?,
        cohort_ref: None,
    };
    let root_kinds = profile.kind.required_roots().to_vec();
    let materials = root_kinds
        .iter()
        .take(MAX_WORLD_COMMIT_ROOTS)
        .map(|kind| {
            let value = molten::codec::record("root-v1", vec![molten::codec::string(kind.as_str())]);
            let bytes = ok("root bytes", molten::codec::canonical_bytes(&value))?;
            let root = ok("root ref", WorldRootRef::parse(*kind, molten::codec::content_ref_from_bytes(&bytes)))?;
            let fence = ok("fence", RevisionFence::new(*kind, format!("{}-source", kind.as_str()), INITIAL_REVISION))?;
            let recheck = (fence.source_id.clone(), RevisionRecheck {
                root_kind: *kind,
                source_id: fence.source_id.clone(),
                current_revision: fence.observed_revision,
                inventory_complete: true,
            });
            let material = (*kind, ObservedRootMaterial {
                observation: RootObservation {
                    root,
                    source_kind: *kind,
                    schema_validated: true,
                    stability: ObservationStability::Mutable(fence),
                    durable: false,
                    inventory_complete: true,
                },
                canonical_bytes: bytes,
            });
            Ok((material, recheck))
        })
        .collect::<TestResult<Vec<_>>>()?;
    let (root_entries, revision_entries): (Vec<_>, Vec<_>) = materials.into_iter().unzip();
    Ok((
        CaptureShellInput {
            version: WorldCommitVersion::V1,
            profile,
            parents: Vec::new(),
            root_kinds,
            bounds: bounds(),
        },
        Roots(root_entries.into_iter().collect()),
        Revisions(revision_entries.into_iter().collect()),
    ))
}
#[test]
fn capture_persists_roots_rechecks_and_publishes_last() -> TestResult {
    // r[verify molten.world_commit.capture]
    let (input, mut roots, mut revisions) = inputs()?;
    let mut store = Store::default();
    let execution = ok("capture", capture_world_commit(&input, &mut roots, &mut store, &mut revisions))?;
    assert_eq!(execution.receipt.receipt.decision, CaptureDecision::Published);
    assert_eq!(store.mutations.last().map(String::as_str), Some("commit"));
    assert_eq!(store.roots.len(), input.root_kinds.len());
    assert!(execution.commit.is_some());
    Ok(())
}
#[test]
fn capture_denies_drift_and_uncertain_publication() -> TestResult {
    // r[verify molten.world_commit.verification]
    let (input, mut roots, mut revisions) = inputs()?;
    revisions.0.values_mut().next().ok_or_else(|| "missing revision".to_string())?.current_revision = DRIFTED_REVISION;
    let mut store = Store::default();
    let drifted = ok("drift receipt", capture_world_commit(&input, &mut roots, &mut store, &mut revisions))?;
    assert_eq!(drifted.receipt.receipt.decision, CaptureDecision::Denied);
    assert!(drifted.receipt.receipt.commit_ref.is_none());
    let (input, mut roots, mut revisions) = inputs()?;
    let mut store = Store {
        outcome: Some(PublicationOutcome::Uncertain),
        ..Store::default()
    };
    let uncertain = ok("uncertain receipt", capture_world_commit(&input, &mut roots, &mut store, &mut revisions))?;
    assert_eq!(uncertain.receipt.receipt.decision, CaptureDecision::Denied);
    assert!(uncertain.receipt.receipt.commit_ref.is_none());

    let (input, mut roots, mut revisions) = inputs()?;
    let root = roots.0.values().next().ok_or_else(|| "missing first root".to_string())?.observation.root.clone();
    let mut store = Store::default();
    store.roots.insert(root.as_str().to_string(), b"corrupt-preexisting-root".to_vec());
    let corrupt = ok("corrupt receipt", capture_world_commit(&input, &mut roots, &mut store, &mut revisions))?;
    assert_eq!(corrupt.receipt.receipt.decision, CaptureDecision::Denied);
    assert!(!store.mutations.as_slice().iter().any(|mutation| mutation == "commit"));
    Ok(())
}
#[test]
fn closure_accepts_shared_ancestor_and_requires_transitive_parent_objects() -> TestResult {
    // r[verify molten.world_commit.restore]
    let (input, roots, _) = inputs()?;
    let request = CaptureRequest {
        version: input.version,
        profile: input.profile,
        parents: Vec::new(),
        observations: roots.0.into_values().map(|material| material.observation).collect(),
        bounds: bounds(),
    };
    let mut core = ok("capture plan", plan_capture(&request))?.core;
    let (subject, left, right, shared) =
        (commit_ref("subject")?, commit_ref("left")?, commit_ref("right")?, commit_ref("shared")?);
    core.parents = vec![left.clone(), right.clone()];
    let roots = root_observations(&core.roots);
    let graph = vec![
        ParentClosureObservation {
            commit_ref: left,
            parents: vec![shared.clone()],
            object_present: true,
        },
        ParentClosureObservation {
            commit_ref: right,
            parents: vec![shared.clone()],
            object_present: true,
        },
        ParentClosureObservation {
            commit_ref: shared.clone(),
            parents: Vec::new(),
            object_present: true,
        },
    ];
    let mut closure_request = ClosureRequest {
        commit_ref: subject,
        core,
        roots,
        parent_graph: graph,
        bounds: bounds(),
    };
    assert!(validate_closure(&closure_request).complete);
    closure_request.parent_graph.retain(|observation| observation.commit_ref != shared);
    assert!(
        validate_closure(&closure_request)
            .issues
            .iter()
            .any(|issue| matches!(issue, ClosureIssue::MissingParentObservation(_)))
    );
    Ok(())
}
#[test]
fn local_store_closure_and_restore_roundtrip() -> TestResult {
    // r[verify molten.world_commit.restore]
    let temporary = ok("temporary root", cap_tempfile::tempdir(cap_tempfile::ambient_authority()))?;
    let storage = ok("storage", Scope::from_dir(NamespaceKind::Storage, ok("clone root", temporary.try_clone())?))?;
    let mut store = ok("store", LocalWorldCommitStore::open(&storage))?;
    let (input, mut roots, mut revisions) = inputs()?;
    let execution = ok("capture", capture_world_commit(&input, &mut roots, &mut store, &mut revisions))?;
    let commit = execution.commit.ok_or_else(|| "missing commit".to_string())?;
    ok("receipt", store.write_capture_receipt(&execution.receipt))?;

    let closure = validate_closure(&ClosureRequest {
        commit_ref: commit.commit_ref.clone(),
        core: commit.core.clone(),
        roots: root_observations(&commit.core.roots),
        parent_graph: Vec::new(),
        bounds: bounds(),
    });
    let plan = ok("plan", plan_restore(&commit.commit_ref, &commit.core, &closure))?;
    assert_eq!(
        plan_restore(&commit_ref("wrong-commit")?, &commit.core, &closure),
        Err(RestoreIssue::ClosureCommitMismatch)
    );
    let mut restore = Restore::default();
    let restored = ok("restore", execute_restore_plan(&plan, &mut restore))?;

    assert!(closure.complete);
    assert_eq!(restore.0, plan.steps);
    assert_eq!(restored.evidence_refs.len(), plan.steps.len());
    assert_eq!(ok("read commit", store.read_commit(&commit.commit_ref))?, commit.bytes);
    Ok(())
}
