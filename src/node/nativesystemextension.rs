#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeNodeRegistryIssue {
    Capacity { actual: usize, maximum: usize },
    DuplicateInstance(String),
    UnknownInstance(String),
    SchemaMismatch,
    ProfileMismatch,
    StaleGeneration { actual: u64, active: u64 },
    StaleIncarnation { actual: u64, active: u64 },
    Removal(Vec<crate::system_extension::GuestDaemonIssue>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeNodeServiceRegistry {
    profile_ref: String,
    max_instances: usize,
    instances: std::collections::BTreeMap<String, crate::system_extension::GuestInstanceRecord>,
}

impl NativeNodeServiceRegistry {
    pub fn new(profile: &crate::system_extension::AdmittedGuestDaemonProfile) -> Self {
        Self {
            profile_ref: profile.profile.profile_ref.clone(),
            max_instances: profile.profile.max_instances,
            instances: std::collections::BTreeMap::new(),
        }
    }

    // r[impl molten.system_extension.native_host.durability]
    // r[impl molten.system_extension.native_host.neutrality]
    pub fn install(
        &mut self,
        instance: crate::system_extension::GuestInstanceRecord,
    ) -> Result<(), NativeNodeRegistryIssue> {
        if instance.schema != crate::system_extension::NATIVE_INSTANCE_STATE_SCHEMA {
            return Err(NativeNodeRegistryIssue::SchemaMismatch);
        }
        if instance.profile_ref != self.profile_ref {
            return Err(NativeNodeRegistryIssue::ProfileMismatch);
        }
        if self.instances.contains_key(&instance.instance_id) {
            return Err(NativeNodeRegistryIssue::DuplicateInstance(instance.instance_id));
        }
        let next_count = self.instances.len().checked_add(1).ok_or(NativeNodeRegistryIssue::Capacity {
            actual: self.instances.len(),
            maximum: self.max_instances,
        })?;
        if next_count > self.max_instances {
            return Err(NativeNodeRegistryIssue::Capacity {
                actual: next_count,
                maximum: self.max_instances,
            });
        }
        debug_assert_eq!(instance.profile_ref, self.profile_ref);
        self.instances.insert(instance.instance_id.clone(), instance);
        debug_assert!(self.instances.len() <= self.max_instances);
        Ok(())
    }

    pub fn replace_recovered(
        &mut self,
        instance: crate::system_extension::GuestInstanceRecord,
    ) -> Result<(), NativeNodeRegistryIssue> {
        let Some(current) = self.instances.get(&instance.instance_id) else {
            return Err(NativeNodeRegistryIssue::UnknownInstance(instance.instance_id));
        };
        if instance.profile_ref != self.profile_ref {
            return Err(NativeNodeRegistryIssue::ProfileMismatch);
        }
        if instance.lifecycle.generation < current.lifecycle.generation {
            return Err(NativeNodeRegistryIssue::StaleGeneration {
                actual: instance.lifecycle.generation.get(),
                active: current.lifecycle.generation.get(),
            });
        }
        if instance.lifecycle.incarnation < current.lifecycle.incarnation {
            return Err(NativeNodeRegistryIssue::StaleIncarnation {
                actual: instance.lifecycle.incarnation.get(),
                active: current.lifecycle.incarnation.get(),
            });
        }
        debug_assert!(instance.lifecycle.generation >= current.lifecycle.generation);
        debug_assert!(instance.lifecycle.incarnation >= current.lifecycle.incarnation);
        self.instances.insert(instance.instance_id.clone(), instance);
        Ok(())
    }

    pub fn get(&self, instance_id: &str) -> Option<&crate::system_extension::GuestInstanceRecord> {
        self.instances.get(instance_id)
    }

    pub fn inventory(&self) -> Vec<&crate::system_extension::GuestInstanceRecord> {
        self.instances.values().collect()
    }

    pub fn remove(
        &mut self,
        instance_id: &str,
    ) -> Result<crate::system_extension::GuestInstanceRecord, NativeNodeRegistryIssue> {
        let instance = self
            .instances
            .get(instance_id)
            .ok_or_else(|| NativeNodeRegistryIssue::UnknownInstance(instance_id.to_string()))?;
        crate::system_extension::admit_guest_removal(instance).map_err(NativeNodeRegistryIssue::Removal)?;
        self.instances
            .remove(instance_id)
            .ok_or_else(|| NativeNodeRegistryIssue::UnknownInstance(instance_id.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system_extension::*;

    const HASH: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const GENERATION: u64 = 1;
    const MAX_INSTANCES: usize = 1;

    fn profile() -> crate::system_extension::AdmittedGuestDaemonProfile {
        admit_guest_daemon_profile(&GuestDaemonProfile {
            schema: NATIVE_HOST_PROFILE_SCHEMA.to_string(),
            profile_id: "node-native-host".to_string(),
            profile_ref: HASH.to_string(),
            execution_profile_ref: HASH.to_string(),
            transport_profile_ref: HASH.to_string(),
            alpn: NATIVE_ALPN.to_string(),
            framing: NATIVE_FRAMING.to_string(),
            max_callback_input_bytes: GENERATION,
            max_callback_output_bytes: GENERATION,
            max_diagnostic_bytes: GENERATION,
            max_materialized_value_bytes: GENERATION,
            max_instances: MAX_INSTANCES,
            max_unresolved_operations: MAX_INSTANCES,
            max_port_bindings: MAX_INSTANCES,
            max_policy_refs: MAX_INSTANCES,
            max_materialized_values: MAX_INSTANCES,
            is_local_live_pilot: true,
            requires_materialized_values: true,
            non_claims: REQUIRED_NATIVE_HOST_NON_CLAIMS.to_vec(),
        })
        .expect("node native profile")
    }

    fn stopped(id: &str) -> crate::system_extension::GuestInstanceRecord {
        crate::system_extension::GuestInstanceRecord {
            schema: crate::system_extension::NATIVE_INSTANCE_STATE_SCHEMA.to_string(),
            instance_id: id.to_string(),
            extension_id: "extension".to_string(),
            service_id: "service".to_string(),
            manifest_ref: HASH.to_string(),
            executable_ref: HASH.to_string(),
            profile_ref: HASH.to_string(),
            state_schema_ref: HASH.to_string(),
            lifecycle: LifecycleState {
                generation: Generation::new(GENERATION),
                incarnation: Incarnation::new(0),
                phase: LifecyclePhase::Stopped,
                restart_attempts: 0,
                health: HealthState::Stopped,
                checkpoint_ref: None,
            },
            usage: ResourceUsage::default(),
            callback_sequence: 0,
            event_sequence: 0,
            state_ref: None,
            checkpoint_ref: None,
            unresolved: Vec::new(),
            completed_operations: Vec::new(),
            completed_operation_refs: Vec::new(),
            evidence_refs: Vec::new(),
            is_accepting_ingress: false,
        }
    }

    #[test]
    fn registry_installs_replaces_and_removes_without_service_name_branches() {
        let mut registry = NativeNodeServiceRegistry::new(&profile());
        registry.install(stopped("one")).expect("install instance");
        assert_eq!(registry.inventory().len(), 1);
        registry.replace_recovered(stopped("one")).expect("replace instance");
        assert_eq!(registry.remove("one").expect("remove instance").instance_id, "one");
    }

    #[test]
    fn registry_rejects_duplicate_capacity_unknown_and_stale_records() {
        let mut registry = NativeNodeServiceRegistry::new(&profile());
        registry.install(stopped("one")).expect("install instance");
        assert!(registry.install(stopped("one")).is_err());
        assert!(registry.install(stopped("two")).is_err());
        assert!(registry.remove("missing").is_err());
        let mut stale = stopped("one");
        stale.lifecycle.generation = Generation::new(0);
        assert!(registry.replace_recovered(stale).is_err());
    }
}
