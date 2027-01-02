use super::*;

impl LogicalSnapshotRestorePort for super::super::local::EmbeddedLogicalCheckpoint {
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
        debug_assert_eq!(identity, component.identity);
        debug_assert_eq!(identity, materialization.observation_ref);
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
        if store.read("active-descriptor")?.is_some_and(|active| active != descriptor_ref.as_bytes()) {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "destination already has a different active world",
            ));
        }
        let admission = self.admitted(descriptor, descriptor_ref)?;
        if state.admission_ref.as_ref() != Some(&admission.admission_ref) {
            return Err(molten_node_host::error::Failure::invalid_harness("runtime activation currentness changed"));
        }
        let activation = encode_activation_bytes(ActivationEncodingInput {
            descriptor_ref,
            destination_ref: &self.destination_ref,
            runtime_state_ref: &runtime_state_ref,
            admission: &admission,
        })?;
        commit_activation(&mut state, Activation {
            descriptor_ref,
            descriptor: &descriptor_bytes,
            image: &image_bytes,
            activation: &activation,
            generation: admission.generation,
        })?;
        state.activated = true;
        state.runtime = Some(runtime);
        verify_activated_image(&state, &image_bytes)?;
        debug_assert!(state.activated);
        debug_assert!(!activation.is_empty());
        Ok(molten_preserves_shell::content_ref_from_bytes(&activation))
    }
}

struct ActivationEncodingInput<'a> {
    descriptor_ref: &'a str,
    destination_ref: &'a str,
    runtime_state_ref: &'a str,
    admission: &'a CheckpointAdmissionObservation,
}

fn encode_activation_bytes(input: ActivationEncodingInput<'_>) -> molten_node_host::error::Result<Vec<u8>> {
    molten_preserves_shell::canonical_bytes(&molten_preserves_shell::record("runtime-spine-activation-v1", vec![
        molten_preserves_shell::string(input.descriptor_ref),
        molten_preserves_shell::string(input.destination_ref),
        molten_preserves_shell::string(input.runtime_state_ref),
        molten_preserves_shell::string(&input.admission.admission_ref),
        molten_preserves_shell::u64_value(input.admission.generation),
        molten_preserves_shell::string("unresolved-effects-not-dispatched"),
    ]))
}

fn commit_activation(
    state: &mut super::super::local::RestoreState,
    activation: Activation<'_>,
) -> molten_node_host::error::Result<()> {
    let super::super::local::RestoreState {
        store,
        activation_attempted,
        ..
    } = state;
    store
        .as_ref()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("runtime handle missing"))?
        .activate(activation, activation_attempted)
}

fn verify_activated_image(
    state: &super::super::local::RestoreState,
    image_bytes: &[u8],
) -> molten_node_host::error::Result<()> {
    let stored = state
        .store
        .as_ref()
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("runtime handle missing"))?
        .read("image")?
        .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("activated image missing after commit"))?;
    if stored != image_bytes {
        return Err(molten_node_host::error::Failure::invalid_harness("activated image readback differs"));
    }
    Ok(())
}
