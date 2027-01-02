//! A disposable live cohort description lowered onto the three- or five-node recipe.
//!
//! An operator supplies one `molten.live-cohort.v1` document (sockets, the signed source binding
//! and the register workload) and the public keys a campaign published ([`published`]). Every other
//! reference is named after the run and a fixed label, so each node and the controller derive the
//! same configuration independently from public material only; signing stays in
//! `authority::provision`. Nothing here creates trust, production admission or source evidence.

pub mod published;
#[cfg(test)]
mod publishedtests;

pub const SCHEMA: &str = "molten.live-cohort.v1";
const ALLOWED_OPERATIONS: [&str; 10] = [
    "init",
    "serve",
    "probe",
    "read",
    "write",
    "teardown",
    "stop",
    "setup",
    "recover",
    "final-read",
];
/// Grants are backdated for clock skew between the hosts that derive them and the node that admits
/// them.
const GRANT_BACKDATE_MS: u64 = 60_000;
const MAX_GRANT_LIFETIME_MS: u64 = 86_400_000;
const TRANSPORT_KEY_FILE: &str = "transport-key.json";
/// The node daemon status shell's current health receipt.
const HEALTH_PATH: &str = "health-receipt.preserves";
const STORAGE_NAMESPACE: &str = "coordination";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Description {
    pub schema: String,
    pub run_id: String,
    pub extension_id: String,
    /// BLAKE3 of the signed runtime binding's `binding.json` (`molten-nix-source-binding-v2`), the
    /// ref each node's source admission reports. Those bytes name the build attestation by
    /// `provenance_ref`, so the cohort pins the attestation without carrying it.
    pub source_binding_ref: String,
    pub workload: crate::live_reliability::profile::Register,
    pub tick_ms: u64,
    pub grant_lifetime_ms: u64,
    /// Three members select `live-raft-static-v1`, five select `live-raft-static-5-v1`; any other
    /// count is denied.
    pub members: Vec<Member>,
}

/// One cohort member. `name` labels its key files and its controller authority root.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    pub name: String,
    pub node_id: String,
    pub endpoint: std::net::SocketAddr,
    pub peer_addr: std::net::SocketAddr,
    pub client_bind_addr: std::net::SocketAddr,
}

/// The unsigned operator material for every member, keyed by member name.
#[derive(Debug, Clone)]
pub struct Lowered {
    pub policy: crate::live_reliability::authority::Policy,
    pub grants: std::collections::BTreeMap<String, crate::live_reliability::authority::Grant>,
    pub readiness: std::collections::BTreeMap<String, super::ReadinessAdmission>,
}

/// Lowers the cohort at wall time `now_ms`. Each deriving host chooses only its own validity
/// window.
pub fn lower(cohort: &Description, keys: &published::PublicKeys, now_ms: u64) -> crate::failures::Result<Lowered> {
    admit(cohort, keys, now_ms)?;
    let nodes = cohort
        .members
        .iter()
        .map(|member| node_input(cohort, member, keys))
        .collect::<crate::failures::Result<Vec<_>>>()?;
    let mut output = super::materialize(super::Input {
        run_id: cohort.run_id.clone(),
        group: group(cohort)?,
        workload: cohort.workload.clone(),
        registry: registry(cohort)?,
        operator: operator(cohort, keys, now_ms),
        mechanisms: mechanisms(cohort)?,
        nodes,
        handler_ref: reference(cohort, "handler")?,
        tick_ms: cohort.tick_ms,
    })?;
    let mut take = |member: &Member| -> crate::failures::Result<_> {
        let grant = output.unsigned_grants.remove(&member.node_id).ok_or_else(|| super::invalid("missing grant"))?;
        let admission = output
            .readiness_admission
            .remove(&member.endpoint.to_string())
            .ok_or_else(|| super::invalid("missing readiness admission"))?;
        Ok(((member.name.clone(), grant), (member.name.clone(), admission)))
    };
    let (grants, readiness): (std::collections::BTreeMap<_, _>, std::collections::BTreeMap<_, _>) = cohort
        .members
        .iter()
        .map(&mut take)
        .collect::<crate::failures::Result<Vec<_>>>()?
        .into_iter()
        .unzip();
    debug_assert_eq!(grants.len(), cohort.members.len());
    debug_assert_eq!(readiness.len(), cohort.members.len());
    Ok(Lowered {
        policy: output.unsigned_policy,
        grants,
        readiness,
    })
}

fn admit(cohort: &Description, keys: &published::PublicKeys, now_ms: u64) -> crate::failures::Result<()> {
    let names = cohort.members.iter().map(|member| member.name.as_str()).collect::<std::collections::BTreeSet<_>>();
    let endpoints = cohort.members.iter().map(|member| member.endpoint.to_string()).collect::<Vec<_>>();
    let is_membership_invalid = cohort.schema != SCHEMA
        || crate::fabric_consistency::raft::admitted_voter_count(cohort.members.len()).is_none()
        || names.len() != cohort.members.len();
    let is_keys_invalid =
        !names.iter().all(|name| is_label(name)) || keys.members.keys().map(String::as_str).ne(names.iter().copied());
    let is_timing_invalid =
        !(1..=MAX_GRANT_LIFETIME_MS).contains(&cohort.grant_lifetime_ms) || now_ms < GRANT_BACKDATE_MS;
    if is_membership_invalid || is_keys_invalid || is_timing_invalid {
        return Err(super::invalid("live cohort names, keys or grant lifetime are not admitted"));
    }
    if cohort.workload.endpoints != endpoints {
        return Err(super::invalid("live cohort workload endpoints differ from its member endpoints"));
    }
    Ok(())
}

/// Lowercase directory label: it names key files and the controller's per-endpoint authority root.
fn is_label(name: &str) -> bool {
    (1..=63).contains(&name.len())
        && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        && !name.starts_with('-')
}

fn node_input(
    cohort: &Description,
    member: &Member,
    keys: &published::PublicKeys,
) -> crate::failures::Result<super::NodeInput> {
    let own = keys.members.get(&member.name).ok_or_else(|| super::invalid("missing member public keys"))?;
    let label = |kind: &str| reference(cohort, &format!("{kind}:{}", member.name));
    debug_assert!(!member.node_id.is_empty());
    debug_assert!(!own.transport.is_empty());
    Ok(super::NodeInput {
        node_id: member.node_id.clone(),
        grant_id: format!("grant-{}", member.name),
        source_binding_ref: cohort.source_binding_ref.clone(),
        endpoint: member.endpoint,
        transport_public_key: own.transport.clone(),
        transport_key_file: TRANSPORT_KEY_FILE.into(),
        bind_addr: member.peer_addr,
        client_bind_addr: member.client_bind_addr,
        // The deployment names each member's exact peer socket; a non-loopback one is admitted as
        // that member's one production unicast bind.
        unicast_bind_ref: (!member.peer_addr.ip().is_loopback()).then(|| label("unicast-bind")).transpose()?,
        probe_public_key: own.probe.clone(),
        client_public_key: keys.client.clone(),
        client_scope_ref: reference(cohort, "client-scope")?,
        transport_capability_ref: reference(cohort, "transport-capability")?,
        time_capability_ref: reference(cohort, "time-capability")?,
        listener_identity_ref: label("listener")?,
        peer_context_ref: reference(cohort, "peer-context")?,
        locator_cohort_ref: reference(cohort, "locator-cohort")?,
        validity: super::super::profiles::EndpointValidityCohortDto {
            cohort_ref: reference(cohort, "validity")?,
            not_before_tick: 0,
            expires_at_tick: 100_000,
        },
        observed_tick: 1,
        transport_admission: super::super::profiles::EndpointAdmissionStateDto {
            registration_active: true,
            transport_capability_active: true,
            protocol_capability_active: true,
            profile_active: true,
            listener_ready: true,
        },
        transport_session_ref: label("session")?,
        storage_namespace: STORAGE_NAMESPACE.into(),
        health_path: HEALTH_PATH.into(),
        supervision_ref: reference(cohort, "supervision")?,
        bindings: crate::fabric_consistency::raft::REQUIRED_REPLICA_PORTS
            .iter()
            .map(|(port, version)| {
                Ok(super::super::setup::launch::PortBinding {
                    port_id: (*port).into(),
                    version: (*version).into(),
                    implementation_profile: "experimental".into(),
                    binding_ref: label(&format!("binding-{port}"))?,
                })
            })
            .collect::<crate::failures::Result<_>>()?,
    })
}

fn group(cohort: &Description) -> crate::failures::Result<super::super::setup::consensus::Group> {
    let label = |name: &str| reference(cohort, name);
    let profile = implementation_profile(cohort)?;
    debug_assert!(!profile.is_empty());
    debug_assert!(!cohort.workload.group.is_empty());
    Ok(super::super::setup::consensus::Group {
        group_id: cohort.workload.group.clone(),
        extension_id: cohort.extension_id.clone(),
        service_id: cohort.workload.service.clone(),
        service_generation: 1,
        application_manifest_ref: label("application-manifest")?,
        engine_algorithm_profile: crate::fabric_consistency::raft::LIVE_RAFT_ALGORITHM_PROFILE.into(),
        engine_implementation_profile: profile.into(),
        membership_ref: label("membership")?,
        config_epoch: 1,
        placement_ref: label("placement")?,
        fencing_ref: label("fencing")?,
        fencing_epoch: 1,
        resource_profile_ref: label("resources")?,
        policy_refs: vec![label("consistency-policy")?],
        non_claims: vec!["live-startup-does-not-prove-production-consensus".into()],
        max_command_bytes: 65_536,
        max_in_flight_operations: 32,
    })
}

/// The live Raft implementation profile the cohort's member count binds.
fn implementation_profile(cohort: &Description) -> crate::failures::Result<&'static str> {
    crate::fabric_consistency::raft::admitted_voter_count(cohort.members.len())
        .map(crate::fabric_consistency::raft::voter_count_implementation_profile)
        .ok_or_else(|| super::invalid("a live cohort has exactly three or five members"))
}

fn registry(cohort: &Description) -> crate::failures::Result<super::super::setup::registry::CatalogAdmission> {
    let [object_key] = cohort.workload.keys.as_slice() else {
        return Err(super::invalid("a live cohort workload names exactly one register key"));
    };
    Ok(super::super::setup::registry::CatalogAdmission {
        object_key: object_key.clone(),
        command_schema_ref: reference(cohort, "command-schema")?,
        endpoints: cohort
            .workload
            .values
            .iter()
            .map(|value| Ok((*value, reference(cohort, &format!("registry-value-{value}"))?)))
            .collect::<crate::failures::Result<_>>()?,
    })
}

fn operator(cohort: &Description, keys: &published::PublicKeys, now_ms: u64) -> super::OperatorInput {
    super::OperatorInput {
        public_key: keys.operator.clone(),
        policy_generation: 1,
        allowed_operations: ALLOWED_OPERATIONS.map(String::from).into(),
        not_before_ms: now_ms.saturating_sub(GRANT_BACKDATE_MS),
        expires_at_ms: now_ms.saturating_add(cohort.grant_lifetime_ms),
        max_grant_lifetime_ms: cohort.grant_lifetime_ms.saturating_add(GRANT_BACKDATE_MS),
    }
}

fn mechanisms(cohort: &Description) -> crate::failures::Result<super::MechanismInput> {
    Ok(super::MechanismInput {
        protocol_id: "registry-protocol".into(),
        adapter_id: "redb".into(),
        namespace_id: "registry".into(),
        registration_authority_ref: reference(cohort, "registration-capability")?,
        operation_deadline_ticks: 500,
        max_span_ticks: 100_000,
    })
}

/// Run-scoped label reference: identical on every host that lowers the same cohort.
fn reference(cohort: &Description, label: &str) -> crate::failures::Result<String> {
    super::identity(&serde_json::json!({
        "schema": "molten.live-cohort-reference.v1", "run_id": cohort.run_id, "label": label,
    }))
}
