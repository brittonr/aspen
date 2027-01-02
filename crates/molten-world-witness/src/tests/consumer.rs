pub(super) struct Fixture {
    _temp_dir: tempfile::TempDir,
    state_path: std::path::PathBuf,
    pub root: molten_node_host::node_state::DirectoryRoot,
}

impl Fixture {
    pub fn new(label: &str) -> Self {
        let temp_dir = tempfile::Builder::new().prefix(label).tempdir().unwrap();
        let state_path = temp_dir.path().join("state");
        let root = molten_node_host::node_state::DirectoryRoot::open(&state_path).unwrap();
        root.create_layout().unwrap();
        Self {
            _temp_dir: temp_dir,
            state_path,
            root,
        }
    }

    pub fn open(&self) -> molten_world_head::LocalTipLedger {
        molten_world_head::LocalTipLedger::open(
            &self.root.namespace(molten_node_host::node_state::NamespaceKind::Storage).unwrap(),
        )
        .unwrap()
    }

    pub fn path(&self) -> std::path::PathBuf {
        self.state_path.join("storage/world-heads.redb")
    }

    /// Seeds a preexisting state fixture, not an authenticated or authorized mutation.
    pub fn seed(&self, claim: &release_channel_index::model::Claim, revision: u64) {
        let mut head_store = self.open();
        let _ = crate::Database::new(&mut head_store).unwrap();
        let highest = highest(claim, revision);
        let head = molten_core::world_head::TipState {
            branch_id: highest.subject.branch_id.clone(),
            branch_class: molten_core::world_head::TipBranchClass::Local,
            head: molten_core::world_commit::WorldCommitRef::new(format!(
                "blake3:{}",
                blake3::hash(&claim.digest).to_hex()
            ))
            .unwrap(),
            generation: claim.generation,
            policy_ref: molten_core::world_head::WorldHeadPolicyRef::new(format!("blake3:{}", "a".repeat(64))).unwrap(),
        };
        let (_, bytes) = molten_world_head::canonical_tip_state(&head).unwrap();
        let highest_bytes = crate::canonical_highest(&highest).unwrap();
        let write = head_store.database().begin_write().unwrap();
        write
            .open_table(redb::TableDefinition::<&str, &[u8]>::new("world_heads_v1"))
            .unwrap()
            .insert(head.branch_id.as_str(), bytes.as_slice())
            .unwrap();
        write
            .open_table(molten_world_head::store::WITNESS_HIGHEST)
            .unwrap()
            .insert(head.branch_id.as_str(), highest_bytes.as_slice())
            .unwrap();
        write.commit().unwrap();
        assert!(!bytes.is_empty());
        assert!(!highest_bytes.is_empty());
    }

    pub fn retained(&self) -> molten_core::world_witness::HighestWitnessState {
        let mut head_store = self.open();
        match crate::Database::new(&mut head_store).unwrap().retained(&branch()).unwrap() {
            molten_core::world_witness::RetainedWitnessState::Present(highest) => highest,
            other => panic!("expected fixture highest state, got {other:?}"),
        }
    }
}

pub(super) fn branch() -> molten_core::world_head::TipBranchId {
    molten_core::world_head::TipBranchId::new("main").unwrap()
}

fn highest(
    claim: &release_channel_index::model::Claim,
    revision: u64,
) -> molten_core::world_witness::HighestWitnessState {
    molten_core::world_witness::HighestWitnessState {
        subject: molten_core::world_witness::WitnessSubject {
            branch_id: branch(),
            generation: claim.generation,
            claim_ref: molten_core::world_head::WorldHeadClaimRef::new(format!(
                "blake3:{}",
                claim.digest.iter().map(|byte| format!("{byte:02x}")).collect::<String>()
            ))
            .unwrap(),
        },
        checkpoint: molten_core::world_witness::SignedCheckpoint {
            provider_id: "fixture-provider".into(),
            checkpoint_id: format!("fixture-checkpoint-{revision}"),
            revision,
            signature_verified: false,
            observed_at: 100,
        },
        consistency_predecessor: None,
        quorum: std::collections::BTreeSet::from(["fixture-provider".into()]),
    }
}
