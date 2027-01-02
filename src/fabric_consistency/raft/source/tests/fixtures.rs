//! Test-only production-admission sources: a synthetic declared environment and its exported
//! policy, bound to a synthetic startup source binding.

pub(crate) const ENVIRONMENT: &str = "synthetic-lan-3host";
pub(crate) const ADDRESSES: [[u8; 4]; 3] = [[192, 0, 2, 10], [192, 0, 2, 11], [192, 0, 2, 12]];

/// The startup source binding the synthetic policy admits: the runtime its evidence ran on.
pub(crate) fn startup_binding() -> String {
    crate::codec::content_ref_from_bytes(b"synthetic evidenced binding.json")
}

/// Another runtime's startup source binding, such as the binding of an upgraded binary.
pub(crate) fn upgraded_startup_binding() -> String {
    crate::codec::content_ref_from_bytes(b"synthetic upgraded binding.json")
}

pub(crate) fn node_id(index: usize) -> String {
    format!("node:synthetic-{index}")
}

/// The synthetic member `index`'s probe public key, or the controller's client key for `None`.
pub(crate) fn public_key(index: Option<usize>) -> String {
    let seed = index.map_or(40, |index| 41 + u8::try_from(index).expect("member index"));
    iroh::SecretKey::from_bytes(&[seed; 32]).public().to_string()
}

pub(crate) fn declaration() -> serde_json::Value {
    let hosts = ADDRESSES
        .iter()
        .enumerate()
        .map(|(index, address)| {
            serde_json::json!({
                "member": format!("synthetic-{index}"),
                "node_id": node_id(index),
                "address": std::net::Ipv4Addr::from(*address).to_string(),
                "interface": "eth0",
                "peer_port": 7400,
                "client_port": 7600,
                "public_port": 7500,
                "hardware": "synthetic",
                "co_tenancy": [],
                "probe_public_key": public_key(Some(index)),
            })
        })
        .collect::<Vec<_>>();
    debug_assert_eq!(hosts.len(), ADDRESSES.len());
    debug_assert!(!ENVIRONMENT.is_empty());
    serde_json::json!({
        "schema": super::super::DECLARATION_SCHEMA,
        "environment": ENVIRONMENT,
        "algorithm_profile": "raft",
        "profile_version": "live-raft-static-v1",
        "implementation_id": "live-raft-static-v1",
        "voters": 3,
        "hosts": hosts,
        "topology": {"controller_client_public_key": public_key(None)},
        "failure_model": {"crash-stop-and-restart": "synthetic"},
        "out_of_model": ["wan"],
    })
}

pub(crate) fn evidence() -> std::collections::BTreeMap<String, String> {
    molten_coordination_core::roster::PRODUCTION_EVIDENCE_CLASSES
        .iter()
        .map(|class| ((*class).to_owned(), crate::codec::content_ref_from_bytes(class.as_bytes())))
        .collect()
}

pub(crate) struct RegistrationRefs<'a> {
    pub(crate) failure_model_ref: &'a str,
    pub(crate) source_binding_ref: &'a str,
}

pub(crate) fn registration_for(refs: RegistrationRefs<'_>) -> serde_json::Value {
    serde_json::json!({
        "environment_policies": [{
            "schema": "molten.consensus.engine-production-policy.v2",
            "policy_id": "synthetic-lan-policy",
            "algorithm_profile": "raft",
            "profile_version": "live-raft-static-v1",
            "implementation_id": "live-raft-static-v1",
            "environment": ENVIRONMENT,
            "failure_model_ref": refs.failure_model_ref,
            "source_binding_ref": refs.source_binding_ref,
            "evidence": evidence(),
            "rollback_posture": "rollback-supported",
        }],
    })
}

pub(crate) fn registration(failure_model_ref: &str) -> serde_json::Value {
    registration_for(RegistrationRefs {
        failure_model_ref,
        source_binding_ref: &startup_binding(),
    })
}

pub(crate) fn policy_bytes() -> Vec<u8> {
    policy_bytes_bound_to(&startup_binding())
}

fn policy_bytes_bound_to(source_binding_ref: &str) -> Vec<u8> {
    let declaration = super::super::parse_declaration(&declaration()).expect("synthetic declaration");
    let registration = registration_for(RegistrationRefs {
        failure_model_ref: &declaration.declaration_ref,
        source_binding_ref,
    });
    let value = super::super::production_policy_value(&registration, ENVIRONMENT).expect("synthetic policy");
    molten_preserves_core::writer::encode_canonical(&value)
}

pub(crate) fn files() -> super::super::AdmissionFiles {
    files_bound_to(&startup_binding())
}

/// The synthetic source whose policy admits `source_binding_ref`.
pub(crate) fn files_bound_to(source_binding_ref: &str) -> super::super::AdmissionFiles {
    super::super::AdmissionFiles {
        environment: ENVIRONMENT.into(),
        policy_hex: hex::encode(policy_bytes_bound_to(source_binding_ref)),
        declaration: declaration(),
    }
}

/// An admission pinned on the binding the synthetic policy names.
pub(crate) fn pinned() -> super::super::PinnedProductionAdmission {
    let source = super::super::VerifiedAdmission::verify(files()).expect("verified source");
    super::super::PinnedProductionAdmission::pin(source, &startup_binding()).expect("pinned admission")
}
