use super::super::*;

pub(in super::super) struct ChoiceClock {
    pub(in super::super) position: u64,
    pub(in super::super) virtual_tick: u64,
}

pub(in super::super) struct DispatchTarget<'a> {
    pub(in super::super) node_id: &'a str,
    pub(in super::super) request_ref: &'a str,
}

impl DeterministicPortRouter {
    pub(in super::super) fn new(world: &SimulatedWorld) -> Self {
        let profiles = world
            .admitted
            .manifest
            .port_profiles
            .iter()
            .cloned()
            .map(|profile| (profile.port_id.clone(), profile))
            .collect();
        debug_assert!(!world.world_ref.is_empty());
        debug_assert!(world.admitted.manifest.bounds.max_resource_units > 0);
        Self {
            profiles,
            faults: world.admitted.manifest.faults.clone(),
            current_choice_position: FIRST_CHOICE_POSITION,
            current_virtual_tick: FIRST_VIRTUAL_TICK,
            dispatching_node: String::new(),
            dispatching_request_ref: String::new(),
            next_submission_ordinal: FIRST_WORKLOAD_SEQUENCE,
            resource_units: 0,
            max_resource_units: world.admitted.manifest.bounds.max_resource_units,
            events: Vec::new(),
            transport: SimulatedTransportState::new(),
            storage: SimulatedStorageState::new(),
            opened_partition_faults: std::collections::BTreeSet::new(),
        }
    }

    pub(in super::super) fn begin_choice(&mut self, clock: ChoiceClock) {
        self.current_choice_position = clock.position;
        self.current_virtual_tick = clock.virtual_tick;
    }

    pub(in super::super) fn set_dispatching(&mut self, target: DispatchTarget<'_>) {
        self.dispatching_node = target.node_id.to_string();
        self.dispatching_request_ref = target.request_ref.to_string();
    }

    pub(in super::super) fn events(&self) -> &[PortEvent] {
        &self.events
    }

    pub(in super::super) fn resource_units(&self) -> u64 {
        self.resource_units
    }

    pub(in super::super) fn transport(&self) -> &SimulatedTransportState {
        &self.transport
    }

    pub(in super::super) fn storage(&self) -> &SimulatedStorageState {
        &self.storage
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    // r[impl molten.fabric_simulation.stateful_storage]
    pub(in super::super) fn step_boundary_faults(&mut self) {
        self.transport.heal_ready_partitions(self.current_virtual_tick);
        let position = self.current_choice_position;
        let tick = self.current_virtual_tick;
        let mut openings = Vec::with_capacity(self.faults.len());
        for fault in &self.faults {
            if fault.kind != SimulationFaultKind::Partition
                || self.opened_partition_faults.contains(&fault.fault_id)
                || !self.fault_is_active(fault, position)
            {
                continue;
            }
            let heals_at_tick = fault
                .duration_choices
                .map_or(NEVER_HEALS_TICK, |duration| tick.checked_add(duration).unwrap_or(NEVER_HEALS_TICK));
            openings.push((fault.fault_id.clone(), SimulatedPartition {
                fault_id: fault.fault_id.clone(),
                destination: fault.target.clone(),
                heals_at_tick,
            }));
        }
        for (fault_id, partition) in openings {
            if self.transport.open_partition(partition).is_ok() {
                self.opened_partition_faults.insert(fault_id);
            }
        }
        debug_assert_eq!(self.current_choice_position, position);
        debug_assert!(self.opened_partition_faults.len() <= self.faults.len());
    }

    pub(in super::super) fn fault_is_active(&self, fault: &SimulationFaultAction, position: u64) -> bool {
        if position < fault.activate_at_choice {
            return false;
        }
        match fault.duration_choices {
            None => true,
            Some(duration) => fault.activate_at_choice.checked_add(duration).is_some_and(|end| position < end),
        }
    }

    pub(in super::super) fn active_fault(&self, profile: &SimulatedPortProfile) -> Option<&SimulationFaultAction> {
        self.faults.iter().find(|fault| {
            fault.boundary == profile.class
                && fault.target == profile.port_id
                && self.fault_is_active(fault, self.current_choice_position)
        })
    }

    pub(in super::super) fn next_submission_ordinal(&mut self) -> Result<u64, crate::fabric::BoundaryError> {
        let ordinal = self.next_submission_ordinal;
        self.next_submission_ordinal = self
            .next_submission_ordinal
            .checked_add(UNIT_RESOURCE_COST)
            .ok_or_else(|| crate::fabric::BoundaryError::malformed("simulation submission ordinal overflow"))?;
        Ok(ordinal)
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub(in super::super) fn submit_transmission(
        &mut self,
        profile: &SimulatedPortProfile,
        effect: &crate::system_extension::TypedEffectRequest,
        fault: Option<&SimulationFaultAction>,
    ) -> Result<String, crate::fabric::BoundaryError> {
        let transmission_id = format!("{}:{}:{}", profile.port_id, effect.request_ref, self.current_choice_position);
        let fault_wait_ticks = fault
            .filter(|fault| fault.kind == SimulationFaultKind::Delay)
            .and_then(|fault| fault.duration_choices)
            .unwrap_or(UNIT_RESOURCE_COST);
        let eligible_at_tick = self
            .current_virtual_tick
            .checked_add(fault_wait_ticks)
            .ok_or_else(|| crate::fabric::BoundaryError::malformed("simulation transport delay tick overflow"))?;
        let transmission = SimulatedTransmission {
            transmission_id: transmission_id.clone(),
            destination: self.dispatching_node.clone(),
            port_id: profile.port_id.clone(),
            request_ref: effect.request_ref.clone(),
            generation: effect.generation.get(),
            submitted_at_tick: self.current_virtual_tick,
            eligible_at_tick,
        };
        self.transport.submit(transmission).map_err(|error| {
            crate::fabric::BoundaryError::malformed(format!("simulation transport submit denied: {error:?}"))
        })?;
        if fault.is_some_and(|fault| fault.kind == SimulationFaultKind::Drop)
            && self.transport.drop_transmission(&transmission_id).is_err()
        {
            return Err(crate::fabric::BoundaryError::malformed("simulation dropped transmission disappeared"));
        }
        let fault_kind = fault.map_or("none", |fault| fault.kind.as_str());
        debug_assert!(!transmission_id.is_empty());
        debug_assert!(eligible_at_tick >= self.current_virtual_tick);
        Ok(blake3_ref(format!("{transmission_id}:{SUBMISSION_ACK_MATERIAL}:{fault_kind}").as_bytes()))
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub(in super::super) fn submit_storage_operation(
        &mut self,
        profile: &SimulatedPortProfile,
        effect: &crate::system_extension::TypedEffectRequest,
        fault: Option<&SimulationFaultAction>,
    ) -> Result<String, crate::fabric::BoundaryError> {
        let operation_id = format!("{}:{}:{}", profile.port_id, effect.request_ref, self.current_choice_position);
        let ordinal = self.next_submission_ordinal()?;
        let operation = SimulatedStorageOperation {
            operation_id: operation_id.clone(),
            port_id: profile.port_id.clone(),
            owner_node_id: self.dispatching_node.clone(),
            request_ref: self.dispatching_request_ref.clone(),
            phase: crate::core_api::world_faults::FaultPhase::AfterPossibleSubmit,
            submission_ordinal: ordinal,
            submitted_at_tick: self.current_virtual_tick,
            eligible_at_tick: self.current_virtual_tick,
        };
        self.storage.submit(operation).map_err(|error| {
            crate::fabric::BoundaryError::malformed(format!("simulation storage submit denied: {error:?}"))
        })?;
        if let Some(fault) = fault.filter(|fault| fault.kind == SimulationFaultKind::Delay) {
            let hold_ticks = fault.duration_choices.unwrap_or(DEFAULT_COMPLETION_DELAY_TICKS);
            let eligible_at_tick = self
                .current_virtual_tick
                .checked_add(hold_ticks)
                .ok_or_else(|| crate::fabric::BoundaryError::malformed("simulation storage delay tick overflow"))?;
            self.storage.hold_completion(&operation_id, eligible_at_tick).map_err(|error| {
                crate::fabric::BoundaryError::malformed(format!("simulation storage hold denied: {error:?}"))
            })?;
        }
        debug_assert!(!operation_id.is_empty());
        debug_assert!(self.next_submission_ordinal > ordinal);
        Ok(blake3_ref(format!("{operation_id}:{SUBMISSION_ACK_MATERIAL}").as_bytes()))
    }

    pub(in super::super) fn push_event(
        &mut self,
        input: PortEventInput<'_>,
    ) -> Result<(), crate::fabric::BoundaryError> {
        let event = port_event(input).map_err(crate::fabric::BoundaryError::from)?;
        self.events.push(event);
        Ok(())
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub(in super::super) fn complete_storage_head(
        &mut self,
        operation_id: &str,
    ) -> Result<String, crate::fabric::BoundaryError> {
        let entry = self.storage.complete(operation_id, self.current_virtual_tick).map_err(|error| {
            crate::fabric::BoundaryError::malformed(format!("simulation storage completion denied: {error:?}"))
        })?;
        let output_ref = blake3_ref(format!("{}:{COMPLETION_ACK_MATERIAL}", entry.entry_id).as_bytes());
        let profile = self
            .profiles
            .values()
            .find(|profile| profile.class == crate::fabric::FabricPortClass::DurableState)
            .cloned()
            .ok_or_else(|| {
                crate::fabric::BoundaryError::malformed("simulation world lacks its durable-state profile")
            })?;
        self.push_event(PortEventInput {
            choice_position: self.current_choice_position,
            class: profile.class,
            port_id: &profile.port_id,
            request_ref: &entry.request_ref,
            output_ref: &output_ref,
            fault: None,
        })?;
        debug_assert!(!operation_id.is_empty());
        debug_assert!(!output_ref.is_empty());
        Ok(output_ref)
    }

    // r[impl molten.fabric_simulation.stateful_transport]
    pub(in super::super) fn deliver_transmission(
        &mut self,
        transmission_id: &str,
    ) -> Result<String, crate::fabric::BoundaryError> {
        let transmission = self.transport.deliver(transmission_id, self.current_virtual_tick).map_err(|error| {
            crate::fabric::BoundaryError::malformed(format!("simulation transport delivery denied: {error:?}"))
        })?;
        let output_ref = blake3_ref(format!("{}:{DELIVERY_ACK_MATERIAL}", transmission.transmission_id).as_bytes());
        let profile = self
            .profiles
            .values()
            .find(|profile| profile.class == crate::fabric::FabricPortClass::Transport)
            .cloned()
            .ok_or_else(|| crate::fabric::BoundaryError::malformed("simulation world lacks its transport profile"))?;
        self.push_event(PortEventInput {
            choice_position: self.current_choice_position,
            class: profile.class,
            port_id: &profile.port_id,
            request_ref: &transmission.request_ref,
            output_ref: &output_ref,
            fault: None,
        })?;
        debug_assert!(!transmission_id.is_empty());
        debug_assert!(!output_ref.is_empty());
        Ok(output_ref)
    }

    // r[impl molten.fabric_simulation.stateful_storage]
    pub(in super::super) fn apply_crash(
        &mut self,
        fault: &SimulationFaultAction,
    ) -> Result<ReferenceCrashRecovery, crate::fabric::BoundaryError> {
        let lost_operations = self.storage.crash_and_recover();
        let durable_entry_request_refs = self.storage().durable_image().request_refs();
        let recovery_ref = blake3_ref(format!("{}:{CRASH_ACK_MATERIAL}", fault.fault_id).as_bytes());
        let profile =
            self.profiles.values().find(|profile| profile.class == fault.boundary).cloned().ok_or_else(|| {
                crate::fabric::BoundaryError::malformed("simulation world lacks the crashed fault boundary profile")
            })?;
        let request_ref = blake3_ref(fault.fault_id.as_bytes());
        self.push_event(PortEventInput {
            choice_position: self.current_choice_position,
            class: profile.class,
            port_id: &profile.port_id,
            request_ref: &request_ref,
            output_ref: &recovery_ref,
            fault: Some(fault.kind),
        })?;
        debug_assert!(!recovery_ref.is_empty());
        debug_assert!(!fault.fault_id.is_empty());
        Ok(ReferenceCrashRecovery {
            fault_id: fault.fault_id.clone(),
            lost_operations,
            durable_entry_request_refs,
        })
    }
}
