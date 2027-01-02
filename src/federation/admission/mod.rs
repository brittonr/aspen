pub mod rules;

pub struct ManifestInput {
    pub extension: crate::system_extension::AdmittedManifest,
    pub generation: u64,
    pub peers: Vec<molten_core::federation::PeerHint>,
    pub bounds: molten_core::federation::PullBounds,
    pub dag_binding_ref: String,
    pub peer_configuration_ref: String,
    pub local_admission_policy_ref: String,
    pub resource_profile_ref: String,
    pub rate_profile_ref: String,
    pub evidence_profile_ref: String,
}

pub struct Manifest {
    input: ManifestInput,
    manifest_ref: String,
    value: preserves::IOValue,
}
impl Manifest {
    pub fn extension(&self) -> &crate::system_extension::AdmittedManifest {
        &self.input.extension
    }
    pub fn generation(&self) -> u64 {
        self.input.generation
    }
    pub fn peers(&self) -> &[molten_core::federation::PeerHint] {
        &self.input.peers
    }
    pub fn bounds(&self) -> &molten_core::federation::PullBounds {
        &self.input.bounds
    }
    pub fn manifest_ref(&self) -> &str {
        &self.manifest_ref
    }
    pub fn value(&self) -> &preserves::IOValue {
        &self.value
    }
    pub fn dag_binding_ref(&self) -> &str {
        &self.input.dag_binding_ref
    }
    pub fn local_policy_ref(&self) -> &str {
        &self.input.local_admission_policy_ref
    }
    pub fn resource_profile_ref(&self) -> &str {
        &self.input.resource_profile_ref
    }
}

// r[impl molten.federated_pull_runtime.manifest]
pub fn admit_manifest(input: ManifestInput) -> crate::failures::Result<Manifest> {
    if !manifest_bounds_valid(&input) {
        return Err(invalid("federation manifest has invalid generation or bounds"));
    }
    validate_bindings(&input)?;
    for reference in [
        &input.peer_configuration_ref,
        &input.local_admission_policy_ref,
        &input.resource_profile_ref,
        &input.rate_profile_ref,
    ] {
        crate::codec::validate_content_ref(reference)?;
        if !input.extension.manifest().policy_refs.contains(reference) {
            return Err(invalid("federation profile is not bound by the admitted extension policy"));
        }
    }
    if input.evidence_profile_ref != input.extension.manifest().evidence_profile_ref {
        return Err(invalid("federation evidence profile differs from admitted extension evidence profile"));
    }
    for (index, peer) in input.peers.iter().enumerate() {
        crate::codec::validate_content_ref(&peer.peer_ref)?;
        crate::codec::validate_content_ref(&peer.signer_ref)?;
        if peer.source != molten_core::federation::LocatorSource::Static
            || peer.observed_at > peer.expires_at
            || input.peers[..index].iter().any(|prior| prior.peer_ref == peer.peer_ref)
        {
            return Err(invalid("static peer configuration malformed or duplicated"));
        }
    }
    if input.peer_configuration_ref != peer_configuration_ref(&input.peers)?
        || input.rate_profile_ref != rate_profile_ref(&input.bounds)?
    {
        return Err(invalid("federation peer or bounded-rate inputs differ from their reviewed canonical profiles"));
    }
    let value = manifest_value(&input);
    let manifest_ref = crate::codec::canonical_hash(&value)?;
    debug_assert!(input.generation > 0);
    debug_assert!(input.peers.len() <= molten_core::federation::MAX_FEDERATION_PEERS);
    Ok(Manifest {
        input,
        manifest_ref,
        value,
    })
}

/// Requires every fabric port and the DAG binding the federation core consumes to be
/// owner-admitted.
fn validate_bindings(input: &ManifestInput) -> crate::failures::Result<()> {
    let required = [
        crate::fabric_crypto_identity::FABRIC_CRYPTO_SIGNATURE_PORT_ID,
        crate::fabric_transport::FABRIC_TRANSPORT_PORT_ID,
        "content-store",
        crate::fabric_time::FABRIC_CLOCK_PORT_ID,
        crate::fabric_time::FABRIC_TIMER_PORT_ID,
        crate::fabric_observability::FABRIC_OBSERVATION_PORT_ID,
    ];
    for port in required {
        if !input.extension.required_port_bindings().iter().any(|binding| binding.binding.key.port_id == port) {
            return Err(invalid("federation manifest missing a required admitted fabric binding"));
        }
    }
    if !input.extension.required_port_bindings().iter().any(|binding| {
        binding.binding_ref == input.dag_binding_ref
            && binding.binding.key.port_id == crate::dag_sync::DAG_SYNC_PORT_ID
            && binding.binding.key.version == crate::dag_sync::DAG_SYNC_PORT_VERSION
    }) {
        return Err(invalid("federation requires an owner-admitted DAG binding"));
    }
    debug_assert!(!input.dag_binding_ref.is_empty());
    debug_assert!(input.extension.required_port_bindings().len() >= required.len());
    Ok(())
}

fn manifest_value(input: &ManifestInput) -> preserves::IOValue {
    crate::codec::record("federated-pull-manifest-v1", vec![
        crate::codec::string(input.extension.manifest_ref()),
        crate::codec::string(&input.extension.manifest().service_id),
        crate::codec::u64_value(input.generation),
        crate::codec::string("federation-pull-v1"),
        crate::codec::sequence(input.extension.all_binding_refs().map(crate::codec::string).collect()),
        crate::codec::sequence(
            [
                &input.dag_binding_ref,
                &input.peer_configuration_ref,
                &input.local_admission_policy_ref,
                &input.resource_profile_ref,
                &input.rate_profile_ref,
                &input.evidence_profile_ref,
            ]
            .iter()
            .map(crate::codec::string)
            .collect(),
        ),
        crate::codec::sequence(
            input
                .peers
                .iter()
                .map(|peer| {
                    crate::codec::record("static-peer", vec![
                        crate::codec::string(&peer.peer_ref),
                        crate::codec::string(&peer.signer_ref),
                        crate::codec::u64_value(peer.observed_at),
                        crate::codec::u64_value(peer.expires_at),
                        crate::codec::bool_value(crate::codec::BooleanAtom::from(peer.available)),
                    ])
                })
                .collect(),
        ),
        bounds_value(&input.bounds),
        crate::codec::sequence(
            [
                "hint-only discovery",
                "no unsolicited import",
                "no automatic merge",
                "no permanent convergence",
                "no remote correctness",
            ]
            .iter()
            .map(crate::codec::string)
            .collect(),
        ),
    ])
}
fn bounds_value(bounds: &molten_core::federation::PullBounds) -> preserves::IOValue {
    crate::codec::record("federation-bounds-v1", vec![
        crate::codec::string(bounds.inventory_entries.to_string()),
        crate::codec::u64_value(bounds.inventory_bytes),
        crate::codec::u64_value(bounds.fetch_bytes),
        crate::codec::u64_value(bounds.dag_nodes),
        crate::codec::u64_value(bounds.content_chunks),
        crate::codec::string(bounds.concurrent_sessions.to_string()),
        crate::codec::u64_value(bounds.query_cadence_ticks),
        crate::codec::u64_value(bounds.freshness),
        crate::codec::u64_value(bounds.session_ticks),
        crate::codec::u64_value(u64::from(bounds.retries)),
        crate::codec::string(bounds.retained_status.to_string()),
    ])
}
fn invalid(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}

pub fn peer_configuration_ref(peers: &[molten_core::federation::PeerHint]) -> crate::failures::Result<String> {
    if peers.len() > molten_core::federation::MAX_FEDERATION_PEERS {
        return Err(invalid("static peer configuration exceeds bound"));
    }
    for peer in peers {
        crate::codec::validate_content_ref(&peer.peer_ref)?;
        crate::codec::validate_content_ref(&peer.signer_ref)?;
        if peer.source != molten_core::federation::LocatorSource::Static {
            return Err(invalid("configured peer must be static"));
        }
    }
    debug_assert!(peers.len() <= molten_core::federation::MAX_FEDERATION_PEERS);
    debug_assert!(peers.iter().all(|peer| peer.source == molten_core::federation::LocatorSource::Static));
    crate::codec::canonical_hash(&crate::codec::record("federation-static-peer-config-v1", vec![
        crate::codec::sequence(
            peers
                .iter()
                .map(|peer| {
                    crate::codec::record("static-peer", vec![
                        crate::codec::string(&peer.peer_ref),
                        crate::codec::string(&peer.signer_ref),
                    ])
                })
                .collect(),
        ),
    ]))
}

pub fn rate_profile_ref(bounds: &molten_core::federation::PullBounds) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&bounds_value(bounds))
}

fn manifest_bounds_valid(input: &ManifestInput) -> bool {
    let is_basic_ok = input.generation != 0 && input.peers.len() <= molten_core::federation::MAX_FEDERATION_PEERS;
    let is_inventory_ok = (1..=molten_core::federation::MAX_FEDERATION_ENTRIES)
        .contains(&input.bounds.inventory_entries)
        && (1..=molten_core::federation::MAX_FEDERATION_ENTRIES).contains(&input.bounds.retained_status);
    let is_sessions_ok =
        (1..=molten_core::federation::MAX_FEDERATION_PEERS).contains(&input.bounds.concurrent_sessions);
    let is_timing_ok =
        input.bounds.freshness != 0 && input.bounds.query_cadence_ticks != 0 && input.bounds.session_ticks != 0;
    is_basic_ok && is_inventory_ok && is_sessions_ok && is_timing_ok
}
