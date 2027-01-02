use super::support::*;
use super::*;

#[derive(Default)]
pub(super) struct MemoryArchive {
    pub(super) commits: std::collections::BTreeMap<String, Vec<u8>>,
    pub(super) roots: std::collections::BTreeMap<String, Vec<u8>>,
}

impl WorldCommitPublicationPort for MemoryArchive {
    fn publish_commit(
        &mut self,
        _commit_ref: &WorldCommitRef,
        _canonical_bytes: &[u8],
    ) -> std::result::Result<crate::world_commit::PublicationOutcome, crate::world_commit::RevisionPortError> {
        Err(crate::world_commit::RevisionPortError::new("fixture", "publication disabled"))
    }

    fn read_commit(
        &self,
        commit_ref: &WorldCommitRef,
    ) -> std::result::Result<Vec<u8>, crate::world_commit::RevisionPortError> {
        self.commits
            .get(commit_ref.as_str())
            .cloned()
            .ok_or_else(|| crate::world_commit::RevisionPortError::new("fixture", "missing commit"))
    }
}

impl WorldImmutableObjectPort for MemoryArchive {
    fn contains_root(
        &self,
        root: &RevisionRootRef,
    ) -> std::result::Result<bool, crate::world_commit::RevisionPortError> {
        Ok(self.roots.contains_key(root.as_str()))
    }

    fn persist_root(
        &mut self,
        _root: &RevisionRootRef,
        _canonical_bytes: &[u8],
    ) -> std::result::Result<(), crate::world_commit::RevisionPortError> {
        Err(crate::world_commit::RevisionPortError::new("fixture", "persistence disabled"))
    }

    fn read_root(
        &self,
        root: &RevisionRootRef,
    ) -> std::result::Result<Vec<u8>, crate::world_commit::RevisionPortError> {
        self.roots
            .get(root.as_str())
            .cloned()
            .ok_or_else(|| crate::world_commit::RevisionPortError::new("fixture", "missing root"))
    }
}

pub(super) fn memory_archive() -> (MemoryArchive, crate::world_commit::CanonicalRevision) {
    let mut store = MemoryArchive::default();
    let roots = SnapshotProfileKind::Logical
        .required_roots()
        .iter()
        .map(|kind| {
            let value =
                crate::codec::record("world-distribution-root-fixture", vec![crate::codec::string(kind.as_str())]);
            let bytes = crate::codec::canonical_bytes(&value).expect("root bytes");
            let reference = crate::codec::content_ref_from_bytes(&bytes);
            let root = RevisionRootRef::parse(*kind, reference).expect("root ref");
            store.roots.insert(root.as_str().to_string(), bytes);
            root
        })
        .collect::<Vec<_>>();
    let core = RevisionBase {
        version: RevisionVersion::V1,
        profile: SnapshotProfile {
            kind: SnapshotProfileKind::Logical,
            profile_ref: SnapshotProfileRef::new(reference("logical-profile")).expect("profile ref"),
            cohort_ref: None,
        },
        parents: Vec::new(),
        roots,
        completeness: CompletenessClaim::for_profile(SnapshotProfileKind::Logical),
    };
    let commit = crate::world_commit::canonical_revision(&core, &revision_bounds()).expect("canonical commit");
    store.commits.insert(commit.commit_ref.as_str().to_string(), commit.bytes.clone());
    assert!(!store.roots.is_empty());
    assert!(store.commits.contains_key(commit.commit_ref.as_str()));
    (store, commit)
}

pub(super) struct ReplicationTransport {
    pub(super) corrupt: bool,
}

impl TransportPort for ReplicationTransport {
    fn fetch(&mut self, action: &Action) -> crate::failures::Result<crate::content_replication::TransferOutcome> {
        Ok(crate::content_replication::TransferOutcome::Received(
            crate::content_replication::TransferEnvelope {
                transfer_ref: reference(if self.corrupt { "corrupt-transfer" } else { "transfer" }),
                transport_verification_ref: reference("transport-verification"),
                operation_id: action.operation_id.clone(),
                content_ref: action.content_ref.clone(),
                manifest_ref: reference("transport-manifest"),
                source_peer: action.source_peer.clone().unwrap_or_else(|| reference("source-peer")),
                target_peer: action.target_peer.clone(),
                generation: CURRENT_GENERATION,
                membership_epoch: CURRENT_GENERATION,
                placement_epoch: CURRENT_GENERATION,
                encoded_bytes: action.encoded_bytes,
                protected: action.preserve_protected_form,
            },
        ))
    }
}

pub(super) struct ReplicationContent {
    pub(super) corrupt: bool,
}

impl ContentPort for ReplicationContent {
    fn inventory(&mut self, _manifest: &Manifest) -> crate::failures::Result<Inventory> {
        Ok(Inventory::default())
    }

    fn verify(
        &mut self,
        action: &Action,
        envelope: &crate::content_replication::TransferEnvelope,
    ) -> crate::failures::Result<crate::content_replication::VerificationObservation> {
        Ok(crate::content_replication::VerificationObservation {
            verification_ref: reference("content-verification"),
            operation_id: action.operation_id.clone(),
            replica: Replica {
                content_ref: action.content_ref.clone(),
                peer_id: action.target_peer.clone(),
                fault_domain: action.fault_domain.clone(),
                generation: CURRENT_GENERATION,
                membership_epoch: CURRENT_GENERATION,
                placement_epoch: CURRENT_GENERATION,
                present: true,
                identity_verified: !self.corrupt,
                pinned: true,
                protected: envelope.protected,
                manifest_ref: envelope.manifest_ref.clone(),
                cleanup_clearance_ref: None,
            },
            identity_verified: !self.corrupt,
            authorization_admitted: true,
        })
    }

    fn cleanup(
        &mut self,
        _action: &Action,
        _admission: &crate::content_replication::CleanupObservation,
    ) -> crate::failures::Result<String> {
        Ok(reference("cleanup"))
    }
}

pub(super) struct DagAuthority;

impl DagAuthorityPort for DagAuthority {
    fn observe_authority(
        &mut self,
        plan: &GraphPullPlan,
    ) -> crate::failures::Result<crate::dag_sync::AuthorityObservation> {
        Ok(crate::dag_sync::AuthorityObservation {
            authority_ref: reference("dag-authority"),
            plan_ref: plan.plan_ref.clone(),
            epoch_ref: plan.epoch_ref.clone(),
            generation: plan.generation,
            admitted: true,
        })
    }
}

pub(super) struct DagResources;

impl DagResourcePort for DagResources {
    fn reserve(&mut self, plan: &GraphPullPlan) -> crate::failures::Result<crate::dag_sync::ResourceObservation> {
        Ok(crate::dag_sync::ResourceObservation {
            reservation_ref: reference("dag-resources"),
            plan_ref: plan.plan_ref.clone(),
            admitted: true,
        })
    }

    fn confirm(
        &mut self,
        plan: &GraphPullPlan,
        _reservation_ref: &str,
    ) -> crate::failures::Result<crate::dag_sync::ResourceObservation> {
        self.reserve(plan)
    }
}

pub(super) struct Progress {
    pub(super) loaded: Option<GraphPullProgress>,
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl DagProgressPort for Progress {
    fn load(&mut self, _epoch_ref: &DagEpochRef) -> crate::failures::Result<Option<GraphPullProgress>> {
        Ok(self.loaded.clone())
    }

    fn store(&mut self, progress: &GraphPullProgress) -> crate::failures::Result<String> {
        self.loaded = Some(progress.clone());
        self.events.borrow_mut().push("progress");
        Ok(reference("durable-progress"))
    }
}

pub(super) struct Observations;

impl DagObservationPort for Observations {
    fn publish_response(&mut self, _response: &crate::dag_sync::CanonicalGraphEntry) -> crate::failures::Result<()> {
        Ok(())
    }

    fn publish_progress(&mut self, _progress: &crate::dag_sync::CanonicalGraphEntry) -> crate::failures::Result<()> {
        Ok(())
    }
}

pub(super) struct DagReceipts {
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
}

impl DagReceiptPort for DagReceipts {
    fn publish_receipt(&mut self, _receipt: &crate::dag_sync::CanonicalGraphEntry) -> crate::failures::Result<()> {
        self.events.borrow_mut().push("dag-receipt");
        Ok(())
    }
}

pub(super) struct ReplicaReceipts {
    pub(super) events: std::rc::Rc<std::cell::RefCell<Vec<&'static str>>>,
    pub(super) count: usize,
}

impl WorldDistributionReceiptPort for ReplicaReceipts {
    fn publish_world_distribution_receipt(&mut self, _receipt: &CanonicalReplicaEntry) -> crate::failures::Result<()> {
        self.events.borrow_mut().push("world-receipt");
        self.count = self.count.saturating_add(1);
        Ok(())
    }
}
