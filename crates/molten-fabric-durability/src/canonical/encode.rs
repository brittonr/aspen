use super::*;

/// Read-only host descriptor consumed by [`ExtensionContext::from_host`], breaking any dependency
/// on the root `system_extension` dispatcher while preserving exact profile-binding checks.
pub trait DurabilityHostDescriptor {
    fn service_id(&self) -> &str;
    fn generation(&self) -> u64;
    fn bound_port_profile(&self, key: &molten_transport_fabric::fabric::FabricPortKey) -> Option<String>;
}

impl ExtensionContext {
    pub fn from_host<H: DurabilityHostDescriptor>(
        host: &H,
        profile: &DurableProfile,
    ) -> molten_node_host::error::Result<Self> {
        let mut bound_ports = Vec::with_capacity(super::model::DURABILITY_PORT_COUNT);
        for port_id in port_ids() {
            if let Some(bound_port) = check_bound_port(host, profile, port_id)? {
                bound_ports.push(bound_port);
            }
        }
        if bound_ports.is_empty() {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "system extension has no admitted durable-state fabric port binding",
            ));
        }
        debug_assert!(!bound_ports.is_empty());
        debug_assert!(bound_ports.len() <= super::model::DURABILITY_PORT_COUNT);
        Ok(Self {
            service_id: host.service_id().to_string(),
            generation: host.generation(),
            profile_id: profile.profile.profile_id.clone(),
            max_operation_bytes: profile.profile.max_operation_bytes,
            bound_ports,
        })
    }

    #[cfg(test)]
    pub(crate) fn from_test_snapshot(
        service_id: &str,
        generation: u64,
        profile: &DurableProfile,
        bound_ports: Vec<String>,
    ) -> Self {
        Self {
            service_id: service_id.to_string(),
            generation,
            profile_id: profile.profile.profile_id.clone(),
            max_operation_bytes: profile.profile.max_operation_bytes,
            bound_ports,
        }
    }

    pub fn admit_operation(
        &self,
        profile: &DurableProfile,
        check: DurableOperationCheck<'_>,
    ) -> molten_node_host::error::Result<()> {
        if self.profile_id != profile.profile.profile_id {
            return Err(molten_node_host::error::Failure::invalid_harness("durability profile substitution denied"));
        }
        if !self.bound_ports.iter().any(|bound| bound == check.port_id) {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "durability port {} is not bound to the system extension",
                check.port_id
            )));
        }
        if self.service_id != check.service_id {
            return Err(molten_node_host::error::Failure::invalid_harness("durability service identity mismatch"));
        }
        if self.generation != check.generation {
            return Err(molten_node_host::error::Failure::invalid_harness(
                "durability operation uses a stale service generation",
            ));
        }
        if check.operation_bytes > self.max_operation_bytes {
            return Err(molten_node_host::error::Failure::invalid_harness(format!(
                "durability operation bytes {} exceed {}",
                check.operation_bytes, self.max_operation_bytes
            )));
        }
        debug_assert_eq!(self.generation, check.generation);
        debug_assert!(check.operation_bytes <= self.max_operation_bytes);
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurableOperationCheck<'a> {
    pub port_id: &'a str,
    pub service_id: &'a str,
    pub generation: u64,
    pub operation_bytes: u64,
}

fn check_bound_port<H: DurabilityHostDescriptor>(
    host: &H,
    profile: &DurableProfile,
    port_id: &str,
) -> molten_node_host::error::Result<Option<String>> {
    let key = molten_transport_fabric::fabric::FabricPortKey {
        port_id: port_id.to_string(),
        version: FABRIC_DURABILITY_PORT_VERSION.to_string(),
    };
    let Some(bound_profile) = host.bound_port_profile(&key) else {
        return Ok(None);
    };
    if bound_profile != profile.profile.profile_id {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "system-extension durability profile {} does not match {}",
            bound_profile, profile.profile.profile_id
        )));
    }
    Ok(Some(port_id.to_string()))
}

pub(super) fn durable_profile_value(profile: &DurableStateProfile) -> preserves::IOValue {
    molten_preserves_shell::record(super::model::DURABILITY_PROFILE_RECORD, vec![
        molten_preserves_shell::string(DURABLE_STATE_PROFILE_SCHEMA),
        field("profile-id", molten_preserves_shell::string(&profile.profile_id)),
        field("declared-profile-ref", molten_preserves_shell::string(&profile.profile_ref)),
        field("adapter-kind", molten_preserves_shell::string(profile.adapter_kind.as_str())),
        field("durability-levels", strings_value(profile.supported_levels.iter().map(|level| level.as_str()))),
        field("max-namespaces", molten_preserves_shell::u64_value(profile.max_namespaces)),
        field("max-log-records", molten_preserves_shell::u64_value(profile.max_log_records)),
        field("max-ordered-entries", molten_preserves_shell::u64_value(profile.max_ordered_entries)),
        field("max-operation-bytes", molten_preserves_shell::u64_value(profile.max_operation_bytes)),
        field("max-namespace-bytes", molten_preserves_shell::u64_value(profile.max_namespace_bytes)),
        field("max-batch-operations", molten_preserves_shell::u64_value(profile.max_batch_operations)),
        field("max-snapshots", molten_preserves_shell::u64_value(profile.max_snapshots)),
        field("max-effect-transactions", molten_preserves_shell::u64_value(profile.max_effect_transactions)),
        field("non-claims", strings_value(profile.non_claims.iter().map(|claim| claim.as_str()))),
        checks(&[
            "canonical-profile",
            "atomicity-domain-explicit",
            "durability-boundary-explicit",
            "local-only-non-claims-complete",
        ]),
    ])
}

pub(super) fn port_ids() -> [&'static str; super::model::DURABILITY_PORT_COUNT] {
    [
        FABRIC_DURABLE_LOG_PORT_ID,
        FABRIC_ORDERED_STORE_PORT_ID,
        FABRIC_SNAPSHOT_PORT_ID,
        FABRIC_EFFECT_TRANSACTION_PORT_ID,
    ]
}

pub(super) fn field(name: &str, value: preserves::IOValue) -> preserves::IOValue {
    molten_preserves_shell::record("field", vec![molten_preserves_shell::string(name), value])
}

pub(super) fn strings_value<'a>(values: impl Iterator<Item = &'a str>) -> preserves::IOValue {
    molten_preserves_shell::sequence(values.map(molten_preserves_shell::string).collect())
}

pub(super) fn checks(values: &[&str]) -> preserves::IOValue {
    field("checks", strings_value(values.iter().copied()))
}

pub(super) fn optional_u64(value: Option<u64>) -> preserves::IOValue {
    match value {
        Some(value) => molten_preserves_shell::record("some", vec![molten_preserves_shell::u64_value(value)]),
        None => molten_preserves_shell::record("none", Vec::new()),
    }
}

pub(super) fn count(value: usize) -> molten_node_host::error::Result<u64> {
    u64::try_from(value)
        .map_err(|_| molten_node_host::error::Failure::invalid_harness("durability collection count overflow"))
}

pub(super) fn validation_error(label: &str, issues: &impl std::fmt::Debug) -> molten_node_host::error::Failure {
    molten_node_host::error::Failure::invalid_harness(format!("{label} validation denied: {issues:?}"))
}
