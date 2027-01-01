pub type Files = std::collections::BTreeMap<String, Vec<u8>>;

pub const REV: &str = "a45d4958a1111111111111111111111111111111";

pub fn ref_of(label: &str) -> String {
    crate::live_reliability::campaign::digest(label.as_bytes())
}

pub fn binding_ref() -> String {
    ref_of("c7-candidate-startup-binding")
}

pub fn controller_key() -> iroh::SecretKey {
    iroh::SecretKey::from_bytes(&[77; 32])
}

pub fn rogue_key() -> iroh::SecretKey {
    iroh::SecretKey::from_bytes(&[99; 32])
}

pub fn member_key(index: u8) -> iroh::SecretKey {
    iroh::SecretKey::from_bytes(&[10 + index; 32])
}

pub fn reader_for(
    files: &Files,
) -> impl FnMut(&str) -> Result<Vec<u8>, crate::testbed::dynamic_evidence::issue::DynamicIssue> + '_ {
    move |path: &str| files.get(path).cloned().ok_or(crate::testbed::dynamic_evidence::issue::DynamicIssue::Read)
}

fn multi_host_entries() -> Vec<serde_json::Value> {
    [
        (
            "molten-vm-bd1",
            "voter",
            "rack-lan-bd",
            "172.16.0.21",
            "172.16.0.0/24",
            "britton-desktop",
            "192.168.1.252",
        ),
        (
            "molten-vm-a1-1",
            "voter",
            "rack-lan-aspen1",
            "172.16.1.21",
            "172.16.1.0/24",
            "aspen1",
            "192.168.1.239",
        ),
        (
            "molten-vm-a3-1",
            "voter",
            "rack-lan-aspen3",
            "172.16.2.21",
            "172.16.2.0/24",
            "aspen3",
            "192.168.1.132",
        ),
        (
            "molten-vm-a2-1",
            "joining-voter",
            "rack-lan-aspen2",
            "172.16.3.21",
            "172.16.3.0/24",
            "aspen2",
            "192.168.1.240",
        ),
    ]
    .into_iter()
    .enumerate()
    .map(|(idx, (member, role, domain, addr, subnet, phys_host, phys_addr))| {
        serde_json::json!({
            "member": member,
            "node_id": format!("node:{member}"),
            "initial_role": role,
            "fault_domain": domain,
            "address": addr,
            "vm_subnet": subnet,
            "hypervisor": "cloud-hypervisor",
            "physical_host": phys_host,
            "physical_address": phys_addr,
            "physical_interface": "eth0",
            "peer_port": 7400,
            "client_port": 7600,
            "public_port": 7500,
            "probe_public_key": member_key(u8::try_from(idx).expect("host index")).public().to_string(),
        })
    })
    .collect()
}

fn nixos_vm_entries() -> Vec<serde_json::Value> {
    [
        ("vm-node-1", "voter", "nixos-vm-domain-1", "192.168.100.11"),
        ("vm-node-2", "voter", "nixos-vm-domain-2", "192.168.100.12"),
        ("vm-node-3", "voter", "nixos-vm-domain-3", "192.168.100.13"),
        ("vm-node-4", "joining-voter", "nixos-vm-domain-4", "192.168.100.14"),
    ]
    .into_iter()
    .enumerate()
    .map(|(idx, (member, role, domain, addr))| {
        serde_json::json!({
            "member": member,
            "node_id": format!("node:{member}"),
            "initial_role": role,
            "fault_domain": domain,
            "address": addr,
            "vm_subnet": "192.168.100.0/24",
            "hypervisor": "qemu-nixos-vm",
            "physical_host": "nix-sandbox-builder",
            "physical_address": "192.168.100.1",
            "physical_interface": "eth0",
            "peer_port": 7400,
            "client_port": 7600,
            "public_port": 7500,
            "probe_public_key": member_key(u8::try_from(idx).expect("host index")).public().to_string(),
        })
    })
    .collect()
}

pub fn multi_host_declaration() -> crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration {
    let doc = serde_json::json!({
        "schema": crate::testbed::dynamic_evidence::classes::DYNAMIC_DECLARATION_SCHEMA,
        "environment": "onix-home-lan-4vm-dynamic-v1",
        "algorithm_profile": "raft",
        "profile_version": crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION,
        "implementation_id": crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION,
        "execution_rail": "multi-host-lan",
        "membership": {
            "mode": "dynamic-single-server-v1",
            "initial_voters": 3,
            "min_voters": 3,
            "max_voters": 4,
            "reconfiguration_sequence": [3, 4, 3],
        },
        "hosts": multi_host_entries(),
        "topology": {
            "segment": "routed-l3-vm-subnets-over-one-l2-lan",
            "nat": "none",
            "membership": "dynamic-single-server-voters",
            "controller": "britton-desktop",
            "controller_client_public_key": controller_key().public().to_string(),
        },
        "placement_readback": {
            "distinct_physical_hosts_required": true,
            "required": true,
            "independent_of_guest_endpoint_signature": true,
            "mode": crate::testbed::dynamic_evidence::classes::PLACEMENT_MODE_HOST_LAYER,
            "verifier_sources": [
                "host-layer-cloud-hypervisor-unit-inventory",
                "host-machine-id-and-lan-interface-digest",
                "static-l3-route-next-hop-per-physical-host",
            ],
            "reject_guest_signature_only": true,
            "reject_same_physical_host_endpoints": true,
            "reject_loopback_paths": true,
            "reject_simulated_network_backends": ["patchbay", "loopback", "in-process"],
        },
        "capability_scope": {
            "cross_host_admissible": true,
            "allowed_families": crate::testbed::dynamic_evidence::classes::CROSS_HOST_FAMILIES,
            "forbidden_families": crate::testbed::dynamic_evidence::classes::NIXOS_VM_FAMILIES,
            "unexecuted_row_status": "not-recorded",
        },
        "evidence_classes": crate::testbed::dynamic_evidence::classes::DYNAMIC_EVIDENCE_CLASSES,
        "admissible_run_kinds": crate::testbed::dynamic_evidence::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS,
    });
    crate::testbed::dynamic_evidence::declaration::parse_dynamic_declaration(&doc)
        .expect("valid multi-host dynamic declaration")
}

pub fn nixos_vm_declaration() -> crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration {
    let doc = serde_json::json!({
        "schema": crate::testbed::dynamic_evidence::classes::DYNAMIC_DECLARATION_SCHEMA,
        "environment": "onix-local-nixos-vm-dynamic-v1",
        "algorithm_profile": "raft",
        "profile_version": crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION,
        "implementation_id": crate::testbed::dynamic_evidence::classes::DYNAMIC_PROFILE_VERSION,
        "execution_rail": "hermetic-nixos-vm",
        "membership": {
            "mode": "dynamic-single-server-v1",
            "initial_voters": 3,
            "min_voters": 3,
            "max_voters": 4,
            "reconfiguration_sequence": [3, 4, 3],
        },
        "hosts": nixos_vm_entries(),
        "topology": {
            "segment": "hermetic-nixos-vm-vlan",
            "nat": "none",
            "membership": "dynamic-single-server-voters",
            "controller": "nixos-vm-test-driver",
            "controller_client_public_key": controller_key().public().to_string(),
        },
        "placement_readback": {
            "distinct_physical_hosts_required": false,
            "required": false,
            "independent_of_guest_endpoint_signature": false,
            "mode": crate::testbed::dynamic_evidence::classes::PLACEMENT_MODE_NIXOS_VM_LOCAL,
            "verifier_sources": ["nixos-vm-test-driver-guest-manifest", "nixos-vm-vlan-address-binding"],
            "reject_guest_signature_only": true,
            "reject_same_physical_host_endpoints": false,
            "reject_loopback_paths": true,
            "reject_simulated_network_backends": ["patchbay", "loopback", "in-process"],
        },
        "capability_scope": {
            "cross_host_admissible": false,
            "allowed_families": crate::testbed::dynamic_evidence::classes::NIXOS_VM_FAMILIES,
            "forbidden_families": crate::testbed::dynamic_evidence::classes::CROSS_HOST_FAMILIES,
            "unexecuted_row_status": "not-recorded",
        },
        "evidence_classes": crate::testbed::dynamic_evidence::classes::DYNAMIC_EVIDENCE_CLASSES,
        "admissible_run_kinds": crate::testbed::dynamic_evidence::classes::ADMISSIBLE_DYNAMIC_RUN_KINDS,
    });
    crate::testbed::dynamic_evidence::declaration::parse_dynamic_declaration(&doc)
        .expect("valid nixos-vm dynamic declaration")
}

pub fn valid_placement(
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
) -> crate::testbed::dynamic_evidence::content::PhysicalPlacementReadback {
    let placements = decl
        .hosts
        .iter()
        .map(|h| crate::testbed::dynamic_evidence::content::HostPlacementRecord {
            node_id: h.node_id.clone(),
            endpoint: h.endpoint(),
            physical_host: h.physical_host.clone(),
            physical_address: h.physical_address,
            host_machine_id_digest: ref_of(&format!("machine-id:{}", h.physical_host)),
            hypervisor_unit: format!("cloud-hypervisor-{}.service", h.member),
            route_next_hop: h.physical_address,
        })
        .collect();
    crate::testbed::dynamic_evidence::content::PhysicalPlacementReadback {
        schema: crate::testbed::dynamic_evidence::classes::PLACEMENT_READBACK_SCHEMA.into(),
        mode: crate::testbed::dynamic_evidence::classes::PLACEMENT_MODE_HOST_LAYER.into(),
        verifier_sources: vec![
            "host-layer-cloud-hypervisor-unit-inventory".into(),
            "host-machine-id-and-lan-interface-digest".into(),
        ],
        placements,
    }
}

pub fn same_host_placement(
    decl: &crate::testbed::dynamic_evidence::declaration::DynamicEnvironmentDeclaration,
) -> crate::testbed::dynamic_evidence::content::PhysicalPlacementReadback {
    let mut readback = valid_placement(decl);
    readback.placements[1].physical_host = readback.placements[0].physical_host.clone();
    readback.placements[1].physical_address = std::net::Ipv4Addr::new(192, 168, 1, 252);
    readback.placements[1].host_machine_id_digest = readback.placements[0].host_machine_id_digest.clone();
    readback
}
