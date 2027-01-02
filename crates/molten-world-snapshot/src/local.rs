// pqc-interop-quarantine: world-snapshot v1 Ed25519 local capture signing interop pending ML-DSA-87
// snapshot v2 migration

use molten_core::world_snapshot::*;

use super::*;

/// One rooted, explicitly admitted runtime-spine composition. Clones share the
/// same recreated live store handle and reconstruction, not ambient root paths.
#[derive(Clone)]
pub struct EmbeddedLogicalCheckpoint {
    pub(super) root: molten_node_host::node_state::DirectoryRoot,
    pub(super) trusted_signer: ed25519_dalek::VerifyingKey,
    pub(super) destination_ref: String,
    pub(super) cohort: CheckpointCohort,
    pub(super) state: std::rc::Rc<std::cell::RefCell<RestoreState>>,
}

#[derive(Default)]
pub(super) struct RestoreState {
    pub descriptor: Option<CheckpointDescriptor>,
    pub descriptor_ref: String,
    pub verified: std::collections::BTreeMap<CheckpointComponentKind, Vec<u8>>,
    pub restored: std::collections::BTreeSet<CheckpointComponentKind>,
    pub store: Option<super::localruntime::RuntimeStore>,
    pub admission_ref: Option<String>,
    pub activation_attempted: bool,
    pub activated: bool,
    pub receipt_attempted: bool,
    pub runtime: Option<molten_engine_shell::RuntimeState>,
}

impl EmbeddedLogicalCheckpoint {
    pub fn open(
        state_root: &std::path::Path,
        trusted_signer: ed25519_dalek::VerifyingKey,
    ) -> molten_node_host::error::Result<Self> {
        Self::from_root(molten_node_host::node_state::DirectoryRoot::open_existing(state_root)?, trusted_signer)
    }

    pub fn from_root(
        root: molten_node_host::node_state::DirectoryRoot,
        trusted_signer: ed25519_dalek::VerifyingKey,
    ) -> molten_node_host::error::Result<Self> {
        let destination_ref = destination_identity(&root)?;
        Ok(Self {
            root,
            trusted_signer,
            destination_ref,
            cohort: observe_local_logical_cohort()?,
            state: std::rc::Rc::new(std::cell::RefCell::new(RestoreState::default())),
        })
    }

    pub fn destination_ref(&self) -> &str {
        &self.destination_ref
    }
    pub fn observed_cohort(&self) -> &CheckpointCohort {
        &self.cohort
    }

    /// Capture an already committed runtime state; this grants no restore authority.
    pub fn prepare_bundle(
        &self,
        image: &super::localprofile::LogicalRuntimeImage,
        commit: molten_core::world_commit::WorldCommitRef,
    ) -> molten_node_host::error::Result<CheckpointDescriptor> {
        let descriptor = super::localprofile::image_descriptor(image, self.cohort.clone(), commit)?;
        for (kind, bytes) in image.projections(&self.cohort)? {
            let directory = molten_node_host::node_state::RelativePath::parse(&format!(
                "storage/world-snapshot/bundle/{}",
                kind.as_str()
            ))?;
            self.root.create_dir_all(&directory)?;
            publish_exact(&self.root, &directory.join("state.preserves")?, &bytes)?;
        }
        Ok(descriptor)
    }

    pub fn component_identity(&self, kind: CheckpointComponentKind) -> molten_node_host::error::Result<String> {
        Ok(molten_preserves_shell::content_ref_from_bytes(&self.component_payload(kind)?))
    }

    fn component_payload(&self, kind: CheckpointComponentKind) -> molten_node_host::error::Result<Vec<u8>> {
        let storage = self.root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
        let tree = storage
            .existing_subdir(&molten_node_host::node_state::RelativePath::parse(&format!(
                "world-snapshot/bundle/{}",
                kind.as_str()
            ))?)?
            .ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness(format!(
                    "missing snapshot component {}",
                    kind.as_str()
                ))
            })?;
        let entries = tree.list_entries()?;
        if entries.len() != 1
            || entries[0].name != "state.preserves"
            || entries[0].kind != molten_node_host::node_state::EntryKind::RegularFile
        {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "unsupported local snapshot component inventory",
            ));
        }
        debug_assert_eq!(entries.len(), 1);
        debug_assert_eq!(entries[0].name, "state.preserves");
        tree.read_entry(&entries[0], MAX_LOCAL_LOGICAL_IMAGE_BYTES)
    }

    pub(super) fn verified_image(&self) -> molten_node_host::error::Result<super::localprofile::LogicalRuntimeImage> {
        let state = self.state.borrow();
        let bytes = state
            .verified
            .get(&CheckpointComponentKind::DurableState)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("runtime image missing"))?;
        let image = super::localprofile::LogicalRuntimeImage::from_bytes(bytes)?;
        if image.projections(&self.cohort)? != state.verified || image.policy_ref != self.current_policy_ref()? {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "runtime component semantics/profile/current policy do not match",
            ));
        }
        Ok(image)
    }
}

#[derive(Debug)]
pub struct EmbeddedLogicalRestoreOutcome {
    pub restore: LogicalCheckpointRestoreOutcome,
    /// The actual reconstructed owner. No unresolved effect has been dispatched.
    pub runtime: molten_engine_shell::RuntimeState,
}

/// Public execution composition. The expected descriptor can only further
/// constrain the observed process cohort, never establish compatibility.
// r[impl molten.world_snapshot.runtime_spine_restore]
// r[impl molten.world_snapshot.runtime_spine_activation]
pub fn restore_local_logical_snapshot(
    adapter: EmbeddedLogicalCheckpoint,
    descriptor: &CheckpointDescriptor,
    expected_destination: &CheckpointCohort,
) -> molten_node_host::error::Result<EmbeddedLogicalRestoreOutcome> {
    if descriptor.class != CheckpointClass::Logical
        || descriptor.profile_ref.as_str() != local_logical_profile_ref()?
        || expected_destination != &adapter.cohort
    {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "unsupported logical profile or expected destination differs from observed runtime cohort; opaque/VM restore denied",
        ));
    }
    {
        let mut state = adapter.state.borrow_mut();
        state.descriptor_ref = canonical_checkpoint_descriptor(descriptor)?.artifact_ref;
        state.descriptor = Some(descriptor.clone());
    }
    let mut materialization = adapter.clone();
    let mut admission = adapter.clone();
    let mut handles = adapter.clone();
    let mut runtime = adapter.clone();
    let mut receipts = adapter.clone();
    let restore = restore_logical_checkpoint(descriptor, &adapter.cohort, LogicalCheckpointPorts {
        materialization: &mut materialization,
        admission: &mut admission,
        handles: &mut handles,
        runtime: &mut runtime,
        receipts: &mut receipts,
    })
    .map_err(|error| {
        let state = adapter.state.borrow();
        let outcome = if state.activated && state.receipt_attempted {
            "activation=completed receipt-publication=failed"
        } else if state.activated {
            "activation=completed post-activation-readback=failed"
        } else if state.activation_attempted {
            "activation=uncertain automatic-retry=denied"
        } else {
            "activation=inactive reconstruction=partial-or-absent"
        };
        molten_node_host::error::Failure::invalid_harness(format!(
            "{outcome} cleanup=retained-for-reconciliation: {error}"
        ))
    })?;
    let runtime = adapter.state.borrow_mut().runtime.take().ok_or_else(|| {
        molten_node_host::error::Failure::invalid_harness("activation=completed reconstructed-runtime-owner=missing")
    })?;
    debug_assert_eq!(descriptor.class, CheckpointClass::Logical);
    debug_assert_eq!(expected_destination, &adapter.cohort);
    Ok(EmbeddedLogicalRestoreOutcome { restore, runtime })
}

impl SnapshotMaterializationPort for EmbeddedLogicalCheckpoint {
    fn observe_component(
        &mut self,
        component: &CheckpointComponent,
    ) -> molten_node_host::error::Result<CheckpointMaterializationObservation> {
        let bytes = self.component_payload(component.kind)?;
        let identity = molten_preserves_shell::content_ref_from_bytes(&bytes);
        let is_verified = identity == component.identity;
        if is_verified {
            molten_preserves_shell::strict_canonical_decode(&bytes)?;
            self.state.borrow_mut().verified.insert(component.kind, bytes);
        }
        Ok(CheckpointMaterializationObservation {
            component_identity: component.identity.clone(),
            observation_ref: identity,
            available: true,
            identity_verified: is_verified,
        })
    }
}

impl CurrentSnapshotAdmissionPort for EmbeddedLogicalCheckpoint {
    fn observe_current(
        &mut self,
        descriptor: &CheckpointDescriptor,
        descriptor_ref: &str,
        destination: &CheckpointCohort,
    ) -> molten_node_host::error::Result<CheckpointAdmissionObservation> {
        if destination != &self.cohort {
            return Err(molten_node_host::error::Failure::invalid_harness("destination cohort is not observed"));
        }
        let admission = self.admitted(descriptor, descriptor_ref)?;
        let mut state = self.state.borrow_mut();
        if state.admission_ref.as_ref().is_some_and(|prior| prior != &admission.admission_ref) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "current admission changed during reconstruction",
            ));
        }
        state.admission_ref = Some(admission.admission_ref.clone());
        Ok(admission)
    }
}

impl SnapshotHostHandlePort for EmbeddedLogicalCheckpoint {
    fn recreate_handles(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String> {
        self.verified_image()?;
        self.state
            .borrow()
            .store
            .as_ref()
            .ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("staged live runtime store handle missing")
            })?
            .verify_handle()?;
        molten_preserves_shell::canonical_hash(&molten_preserves_shell::record(
            "runtime-spine-recreated-handles-v1",
            vec![
                molten_preserves_shell::string(descriptor_ref),
                molten_preserves_shell::string(&self.destination_ref),
                molten_preserves_shell::string("capability-derived-ledger/redb"),
            ],
        ))
    }
}

impl SnapshotReceiptPort for EmbeddedLogicalCheckpoint {
    fn publish_receipt(&mut self, receipt_ref: &str, bytes: &[u8]) -> molten_node_host::error::Result<()> {
        self.state.borrow_mut().receipt_attempted = true;
        molten_preserves_shell::validate_content_ref(receipt_ref)?;
        molten_preserves_shell::strict_canonical_decode(bytes)?;
        let directory = molten_node_host::node_state::RelativePath::parse("storage/world-snapshot/receipts")?;
        self.root.create_dir_all(&directory)?;
        publish_exact(
            &self.root,
            &directory.join(&format!("{}.preserves", receipt_ref.trim_start_matches("blake3:")))?,
            bytes,
        )
    }
}

pub(super) fn publish_exact(
    root: &molten_node_host::node_state::DirectoryRoot,
    path: &molten_node_host::node_state::RelativePath,
    bytes: &[u8],
) -> molten_node_host::error::Result<()> {
    if root.try_exists(path)? {
        if root.read(path, MAX_LOCAL_LOGICAL_IMAGE_BYTES)? != bytes {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "snapshot publication conflicts with retained bytes",
            ));
        }
        Ok(())
    } else {
        root.write_new(path, bytes)
    }
}

pub(super) fn destination_identity(
    root: &molten_node_host::node_state::DirectoryRoot,
) -> molten_node_host::error::Result<String> {
    let mut values = Vec::with_capacity(2);
    for name in ["config.preserves", "identity.preserves"] {
        let bytes = root.read(&molten_node_host::node_state::RelativePath::parse(name)?, 1_048_576)?;
        molten_preserves_shell::strict_canonical_decode(&bytes)?;
        values.push(molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(&bytes)));
    }
    molten_preserves_shell::canonical_hash(&molten_preserves_shell::record("runtime-spine-destination-v2", values))
}
