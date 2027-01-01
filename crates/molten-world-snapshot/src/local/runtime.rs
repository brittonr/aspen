use redb::ReadableDatabase;
use redb::ReadableTable;

use super::*;

const TABLE: redb::TableDefinition<&str, &[u8]> = redb::TableDefinition::new("logical_runtime_restore_v1");
const STATE_STEPS: &[molten_core::world_snapshot::CheckpointComponentKind] = &[
    molten_core::world_snapshot::CheckpointComponentKind::DurableState,
    molten_core::world_snapshot::CheckpointComponentKind::Tasks,
    molten_core::world_snapshot::CheckpointComponentKind::History,
    molten_core::world_snapshot::CheckpointComponentKind::Effects,
    molten_core::world_snapshot::CheckpointComponentKind::Scheduler,
    molten_core::world_snapshot::CheckpointComponentKind::Time,
    molten_core::world_snapshot::CheckpointComponentKind::Entropy,
];

struct Activation<'a> {
    descriptor_ref: &'a str,
    descriptor: &'a [u8],
    image: &'a [u8],
    activation: &'a [u8],
    generation: u64,
}

pub(super) struct RuntimeStore {
    database: redb::Database,
}

impl RuntimeStore {
    pub(super) fn open(root: &molten_node_host::node_state::DirectoryRoot) -> molten_node_host::error::Result<Self> {
        Self::open_mode(root, true)
    }

    fn open_mode(
        root: &molten_node_host::node_state::DirectoryRoot,
        allow_create: bool,
    ) -> molten_node_host::error::Result<Self> {
        let store = molten_local_materialization::local_store::DurableStoreRoot::from_ledger(
            &root.ledger_store()?,
            &molten_local_materialization::local_store::Locator::parse("world-snapshot")?,
        )?;
        let path = molten_local_materialization::local_store::Locator::parse("runtime.redb")?;
        let is_existing = store.root().try_exists(&path)?;
        if !is_existing && !allow_create {
            return Err(molten_node_host::error::Failure::invalid_harness("no retained logical runtime store"));
        }
        let file = if is_existing {
            store.root().open_database_file(&path)?
        } else {
            store.root().create_database_file(&path)?
        };
        if is_existing && file.metadata().map_err(store_error)?.len() == 0 {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "existing runtime store is empty; reconciliation required",
            ));
        }
        let mut builder = redb::Database::builder();
        if is_existing {
            builder.set_repair_callback(|repair| repair.abort());
        }
        let database = builder.create_file(file).map_err(store_error)?;
        if is_existing {
            database.begin_read().map_err(store_error)?.open_table(TABLE).map_err(store_error)?;
        } else {
            let write = database.begin_write().map_err(store_error)?;
            {
                write.open_table(TABLE).map_err(store_error)?;
            }
            write.commit().map_err(store_error)?;
        }
        Ok(Self { database })
    }

    pub(super) fn verify_handle(&self) -> molten_node_host::error::Result<()> {
        self.database.begin_read().map_err(store_error)?.open_table(TABLE).map_err(store_error)?;
        Ok(())
    }

    fn read(&self, key: &str) -> molten_node_host::error::Result<Option<Vec<u8>>> {
        let read = self.database.begin_read().map_err(store_error)?;
        let table = read.open_table(TABLE).map_err(store_error)?;
        let value = table.get(key).map_err(store_error)?;
        let Some(value) = value else {
            return Ok(None);
        };
        let length_bytes = u64::try_from(value.value().len()).map_err(store_error)?;
        if length_bytes > MAX_LOCAL_LOGICAL_IMAGE_BYTES {
            return Err(molten_node_host::error::Failure::invalid_harness("stored runtime state exceeds byte bound"));
        }
        Ok(Some(value.value().to_vec()))
    }

    fn stage(
        &self,
        descriptor: &str,
        component: &molten_core::world_snapshot::CheckpointComponent,
        bytes: &[u8],
    ) -> molten_node_host::error::Result<()> {
        let key = format!("staged/{descriptor}/{}", component.kind.as_str());
        let write = self.database.begin_write().map_err(store_error)?;
        {
            let mut table = write.open_table(TABLE).map_err(store_error)?;
            if let Some(prior) = table.get(key.as_str()).map_err(store_error)?
                && prior.value() != bytes
            {
                return Err(molten_node_host::error::Failure::invalid_harness("staged runtime component changed"));
            }
            table.insert(key.as_str(), bytes).map_err(store_error)?;
        }
        write.commit().map_err(store_error)?;
        if self.read(&key)?.as_deref() != Some(bytes) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "staged runtime component readback differs before activation",
            ));
        }
        Ok(())
    }

    fn activate(&self, input: Activation<'_>, commit_started: &mut bool) -> molten_node_host::error::Result<()> {
        let Activation {
            descriptor_ref,
            descriptor,
            image,
            activation,
            generation,
        } = input;
        let write = self.database.begin_write().map_err(store_error)?;
        {
            let mut table = write.open_table(TABLE).map_err(store_error)?;
            if let Some(active) = table.get("active-descriptor").map_err(store_error)?
                && active.value() != descriptor_ref.as_bytes()
            {
                return Err(molten_node_host::error::Failure::invalid_harness(
                    "destination already has a different active world; replacement requires separate authority",
                ));
            }
            if let Some(previous) = table.get("activation").map_err(store_error)? {
                let decoded = molten_preserves_shell::strict_canonical_decode(previous.value())?;
                let fields =
                    molten_preserves_shell::simple_record_fields(&decoded.value, "runtime-spine-activation-v1", 6)?;
                let previous_generation = fields[4]
                    .as_u64()
                    .ok_or_else(|| {
                        molten_node_host::error::Failure::invalid_harness("retained activation generation missing")
                    })?
                    .map_err(store_error)?;
                let retained_descriptor =
                    molten_preserves_shell::required_string_field(&fields[0], "retained activation descriptor")?;
                let is_generation_valid = previous_generation != 0 && generation >= previous_generation;
                let is_in_place_change = generation == previous_generation && previous.value() != activation;
                if retained_descriptor != descriptor_ref || !is_generation_valid || is_in_place_change {
                    return Err(molten_node_host::error::Failure::invalid_harness(
                        "retained activation admission/generation cannot regress or change in place",
                    ));
                }
                if previous.value() == activation {
                    return Ok(());
                }
            }
            table.insert("descriptor", descriptor).map_err(store_error)?;
            table.insert("image", image).map_err(store_error)?;
            table.insert("activation", activation).map_err(store_error)?;
            table.insert("active-descriptor", descriptor_ref.as_bytes()).map_err(store_error)?;
        }
        *commit_started = true;
        write.commit().map_err(store_error)
    }
}

impl LogicalSnapshotRestorePort for super::local::EmbeddedLogicalCheckpoint {
    fn restore_component(
        &mut self,
        step: molten_core::world_snapshot::CheckpointRestoreStep,
        component: &molten_core::world_snapshot::CheckpointComponent,
        materialization: &CheckpointMaterializationObservation,
    ) -> molten_node_host::error::Result<CheckpointStepObservation> {
        if self.state.borrow().store.is_none() {
            self.verified_image()?;
            let store = RuntimeStore::open(&self.root)?;
            self.state.borrow_mut().store = Some(store);
        }
        let state = self.state.borrow();
        let bytes = state
            .verified
            .get(&component.kind)
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("unverified runtime component"))?;
        let identity = molten_preserves_shell::content_ref_from_bytes(bytes);
        if identity != materialization.observation_ref || identity != component.identity {
            return Err(molten_node_host::error::Failure::invalid_harness("runtime component materialization changed"));
        }
        state
            .store
            .as_ref()
            .ok_or_else(|| {
                molten_node_host::error::Failure::invalid_harness("live runtime store handle was not recreated")
            })?
            .stage(&state.descriptor_ref, component, bytes)?;
        drop(state);
        self.state.borrow_mut().restored.insert(component.kind);
        Ok(CheckpointStepObservation {
            step,
            observation_ref: identity,
        })
    }

    fn activate(&mut self, descriptor_ref: &str) -> molten_node_host::error::Result<String> {
        let image = self.verified_image()?;
        let image_bytes = image.canonical_bytes()?;
        let runtime_state_ref = image.snapshot.snapshot_ref();
        let runtime = molten_engine_shell::RuntimeState::from_snapshot(image.snapshot)?;
        let mut state = self.state.borrow_mut();
        if state.restored.len() != STATE_STEPS.len() || STATE_STEPS.iter().any(|kind| !state.restored.contains(kind)) {
            return Err(molten_node_host::error::Failure::invalid_harness("runtime reconstruction is incomplete"));
        }
        let descriptor = state
            .descriptor
            .as_ref()
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("restore descriptor missing"))?;
        let descriptor_bytes = canonical_checkpoint_descriptor(descriptor)?.bytes;
        let store = state
            .store
            .as_ref()
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("runtime handle missing"))?;
        // A different active descriptor is a known pre-effect refusal, not an
        // uncertain commit. The database lock is held for this adapter lifetime.
        if store.read("active-descriptor")?.is_some_and(|active| active != descriptor_ref.as_bytes()) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "destination already has a different active world",
            ));
        }
        let admission = self.admitted(descriptor, descriptor_ref)?;
        if state.admission_ref.as_ref() != Some(&admission.admission_ref) {
            return Err(molten_node_host::error::Failure::invalid_harness("runtime activation currentness changed"));
        }
        let activation = molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record(
            "runtime-spine-activation-v1",
            vec![
                molten_preserves_shell::string(descriptor_ref),
                molten_preserves_shell::string(&self.destination_ref),
                molten_preserves_shell::string(runtime_state_ref),
                molten_preserves_shell::string(&admission.admission_ref),
                molten_preserves_shell::u64_value(admission.generation),
                molten_preserves_shell::string("unresolved-effects-not-dispatched"),
            ],
        ))?;
        {
            let super::local::RestoreState {
                store,
                activation_attempted,
                ..
            } = &mut *state;
            store
                .as_ref()
                .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("runtime handle missing"))?
                .activate(
                    Activation {
                        descriptor_ref,
                        descriptor: &descriptor_bytes,
                        image: &image_bytes,
                        activation: &activation,
                        generation: admission.generation,
                    },
                    activation_attempted,
                )?;
        }
        state.activated = true;
        state.runtime = Some(runtime);
        // Reopen/read through the actual typed store, not the bundle or supplied descriptor.
        let stored = state
            .store
            .as_ref()
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("runtime handle missing"))?
            .read("image")?
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("activated image missing after commit"))?;
        if stored != image_bytes {
            return Err(molten_node_host::error::Failure::invalid_harness("activated image readback differs"));
        }
        Ok(molten_preserves_shell::content_ref_from_bytes(&activation))
    }
}

#[path = "runtime/readback.rs"]
mod readback;

pub use self::readback::EmbeddedExecutionAudit;
pub use self::readback::read_local_logical_runtime;

fn store_error(error: impl std::fmt::Display) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("logical runtime Redb store: {error}"))
}
