use super::*;

pub(super) fn reference(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

pub(super) struct Harness {
    pub(super) _workspace: tempfile::TempDir,
    pub(super) root: molten_node_host::node_state::DirectoryRoot,
    pub(super) signer: ed25519_dalek::SigningKey,
    pub(super) descriptor: CheckpointDescriptor,
    pub(super) destination_ref: String,
    pub(super) current: LocalCurrentAdmission,
    pub(super) image: LogicalRuntimeImage,
}

impl Harness {
    pub(super) fn new(label: &str) -> Self {
        let workspace = tempfile::Builder::new().prefix(label).tempdir().expect("workspace");
        let root = molten_node_host::node_state::DirectoryRoot::open(workspace.path()).expect("root");
        root.create_layout().expect("layout");
        for name in ["config.preserves", "identity.preserves"] {
            let bytes = molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(
                "explicit-experimental-snapshot-node-v1",
                vec![molten_preserves_shell::string(name)],
            ))
            .expect("node binding");
            root.write(&molten_node_host::node_state::RelativePath::parse(name).expect("path"), &bytes)
                .expect("node identity");
        }
        let signer = ed25519_dalek::SigningKey::from_bytes(&[7; 32]); // explicitly experimental fixture authority
        let adapter = EmbeddedLogicalCheckpoint::from_root(root.clone(), signer.verifying_key()).expect("adapter");
        let image = build_harness_image();
        let descriptor = adapter
            .prepare_bundle(
                &image,
                molten_core::world_commit::WorldCommitRef::new(reference("commit")).expect("commit"),
            )
            .expect("bundle");
        let current = LocalCurrentAdmission {
            policy_ref: image.policy_ref.clone(),
            capability_ref: reference("capability"),
            revocation_ref: reference("revocation-1"),
            resource_ref: reference("fixed-bounded-runtime-resources"),
            adapter_ref: reference("local-runtime-spine-redb"),
            generation: 1,
            allowed: true,
            expires_unix_seconds: u64::MAX,
        };
        let fixture = Self {
            _workspace: workspace,
            root,
            signer,
            descriptor,
            destination_ref: adapter.destination_ref().to_string(),
            current,
            image,
        };
        debug_assert!(fixture.current.allowed);
        debug_assert!(!fixture.destination_ref.is_empty());
        fixture.admit(&fixture.current, &fixture.signer);
        fixture
    }

    pub(super) fn admit(&self, current: &LocalCurrentAdmission, signer: &ed25519_dalek::SigningKey) {
        let descriptor_ref = canonical_checkpoint_descriptor(&self.descriptor).expect("descriptor").artifact_ref;
        let grant = sign_local_admission(LocalAdmissionInput {
            signer,
            descriptor_ref: &descriptor_ref,
            profile_ref: self.descriptor.profile_ref.as_str(),
            cohort_ref: self.descriptor.cohort.cohort_ref.as_str(),
            destination_ref: &self.destination_ref,
            current: current.clone(),
        })
        .expect("signed current grant");
        self.write("storage/world-snapshot/current.json", &serde_json::to_vec(current).expect("current"));
        self.write("storage/world-snapshot/admission.json", &grant);
    }

    pub(super) fn write(&self, path: &str, bytes: &[u8]) {
        self.root
            .write(&molten_node_host::node_state::RelativePath::parse(path).expect("path"), bytes)
            .expect("write");
    }
    pub(super) fn adapter(&self) -> EmbeddedLogicalCheckpoint {
        EmbeddedLogicalCheckpoint::from_root(self.root.clone(), self.signer.verifying_key()).expect("adapter")
    }
    pub(super) fn restore(&self) -> molten_node_host::error::Result<EmbeddedLogicalRestoreOutcome> {
        restore_local_logical_snapshot(self.adapter(), &self.descriptor, &self.descriptor.cohort)
    }
}

fn build_harness_image() -> LogicalRuntimeImage {
    let mut runtime = molten_engine_shell::RuntimeState::new(7);
    let value = molten_engine_shell::RuntimeValue::string("ready");
    let mut history = Vec::with_capacity(4096);
    for step in [
        molten_engine_shell::RuntimeStep::Assert {
            actor: "producer".into(),
            value: value.clone(),
        },
        molten_engine_shell::RuntimeStep::Observe {
            actor: "consumer".into(),
            pattern: value.clone(),
        },
        molten_engine_shell::RuntimeStep::Send {
            from: "producer".into(),
            to: "consumer".into(),
            body: value.clone(),
        },
        molten_engine_shell::RuntimeStep::Clock {
            actor: "producer".into(),
        },
        molten_engine_shell::RuntimeStep::Random {
            actor: "producer".into(),
            upper: 100,
        },
    ] {
        let events = runtime.apply_step(&step);
        assert!(
            events.len() <= 4095_usize.saturating_sub(history.len()),
            "fixture history leaves room for unresolved effect"
        );
        history.extend(events.iter().map(|event| event.to_value()));
    }
    let (events, _) = runtime
        .apply_facet_create(molten_engine_shell::FacetCreate {
            actor: "producer",
            facet_id: "facet:root",
            parent: None,
            stop_handler_ref: None,
        })
        .expect("facet");
    history.extend(events.iter().map(|event| event.to_value()));
    let (events, _) = runtime
        .apply_facet_assert(
            molten_engine_shell::FacetTarget {
                actor: "producer",
                facet_id: "facet:root",
            },
            &value,
        )
        .expect("facet assertion");
    history.extend(events.iter().map(|event| event.to_value()));
    let unresolved = runtime
        .begin_effect_for_step(&molten_engine_shell::RuntimeStep::Clock {
            actor: "producer".into(),
        })
        .expect("checked effect sequence")
        .expect("unresolved request");
    history.push(unresolved.to_value());
    debug_assert!(!history.is_empty());
    LogicalRuntimeImage {
        snapshot: runtime.snapshot(),
        history,
        unresolved_effects: vec![unresolved],
        policy_ref: reference("policy"),
    }
}
