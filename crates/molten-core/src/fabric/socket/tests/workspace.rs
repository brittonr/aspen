use crate::fabric::*;

const CONFORMANCE_REF: &str = "blake3:1111111111111111111111111111111111111111111111111111111111111111";

// r[verify molten.fabric_transport.continuity_workspace_port_registry]
// r[verify molten.fabric_transport.continuity_workspace_workload_neutrality]
#[test]
fn default_host_policy_advertises_zero_handoff_ports_and_denies_unsolicited_frames() {
    let policy = ContinuityHostPolicy::default_off();
    assert!(policy.advertised_ports().is_empty());

    let descriptors = default_continuity_workspace_port_descriptors(CONFORMANCE_REF);
    assert_eq!(descriptors.len(), 4);
    for descriptor in &descriptors {
        assert!(!descriptor.enabled, "all onix.mesh.* ports must ship default-off");
        assert_eq!(descriptor.schema, FABRIC_PORT_DESCRIPTOR_SCHEMA);
        assert_eq!(descriptor.implementation_profile, CONTINUITY_PORT_PROFILE);
        assert_eq!(descriptor.non_claims, REQUIRED_FABRIC_NON_CLAIMS);
    }

    let registry = build_continuity_port_registry(&policy, CONFORMANCE_REF).expect("default-off registry valid");
    let mut router = ContinuityPortRouter::new();
    assert!(router.advertised_ports().is_empty());

    for port_id in CONTINUITY_WORKSPACE_PORT_IDS {
        let requirement = continuity_port_requirement(port_id).expect("known continuity port");
        let bind_err = router
            .bind_port(&registry, &requirement, "onix-mesh-ext", 1)
            .expect_err("default-off port must deny binding");
        assert!(matches!(
            bind_err,
            ContinuityPortIssue::RegistryResolutionDenied(ref issues)
                if issues.contains(&FabricPortIssue::DisabledPort(FabricPortKey {
                    port_id: port_id.to_string(),
                    version: CONTINUITY_PORT_VERSION.to_string(),
                }))
        ));
        let frame_err = router
            .admit_inbound_frame_route(port_id, 1)
            .expect_err("default-off port must reject unsolicited frame before dispatch");
        assert_eq!(frame_err, ContinuityPortIssue::UnsolicitedPortFrame {
            port_id: port_id.to_string(),
        });
    }
    assert!(router.advertised_ports().is_empty());
}

// r[verify molten.fabric_transport.continuity_workspace_port_registry]
#[test]
fn explicitly_admitted_handoff_port_resolves_and_binds_over_iroh_mesh_pool_v2() {
    let mut policy = ContinuityHostPolicy::default_off();
    policy.enable_port(CONTINUITY_DATASPACE_PORT_ID).expect("valid port opt-in");
    assert_eq!(policy.advertised_ports(), vec![CONTINUITY_DATASPACE_PORT_ID]);

    let registry = build_continuity_port_registry(&policy, CONFORMANCE_REF).expect("opted-in registry");
    let requirement = continuity_port_requirement(CONTINUITY_DATASPACE_PORT_ID).expect("dataspace requirement");
    let mut router = ContinuityPortRouter::new();
    let active = router
        .bind_port(&registry, &requirement, "onix-mesh-ext", 7)
        .expect("explicitly enabled port binds");

    assert_eq!(active.binding.key.port_id, CONTINUITY_DATASPACE_PORT_ID);
    assert_eq!(active.binding.key.version, CONTINUITY_PORT_VERSION);
    assert_eq!(active.extension_id, "onix-mesh-ext");
    assert_eq!(active.service_generation, 7);
    assert_eq!(active.wire_spec.alpn, IROH_MESH_POOL_ALPN);
    assert_eq!(active.wire_spec.workload_neutral_non_claims, &CONTINUITY_WORKLOAD_NEUTRAL_NON_CLAIMS);
    assert_eq!(router.advertised_ports(), vec![CONTINUITY_DATASPACE_PORT_ID]);

    let routed = router.admit_inbound_frame_route(CONTINUITY_DATASPACE_PORT_ID, 7).expect("active route admits");
    assert_eq!(routed.service_generation, 7);

    // Other three ports remain strictly disabled and deny unsolicited frames.
    for disabled_id in [MESH_DROP_PORT_ID, MESH_LEASE_PORT_ID, MESH_LENS_PORT_ID] {
        assert_eq!(
            router.admit_inbound_frame_route(disabled_id, 7),
            Err(ContinuityPortIssue::UnsolicitedPortFrame {
                port_id: disabled_id.to_string(),
            })
        );
    }
}

// r[verify molten.fabric_transport.continuity_workspace_port_registry]
#[test]
fn version_mismatch_duplicate_active_and_over_authorizing_bindings_deny_without_fallback() {
    let mut policy = ContinuityHostPolicy::default_off();
    policy.enable_port(MESH_LEASE_PORT_ID).expect("enable lease");
    let registry = build_continuity_port_registry(&policy, CONFORMANCE_REF).expect("registry");
    let mut router = ContinuityPortRouter::new();

    // Version mismatch denies without fallback.
    let mut v2_req = continuity_port_requirement(MESH_LEASE_PORT_ID).expect("lease req");
    v2_req.version = "v2".to_string();
    let v2_err = router.bind_port(&registry, &v2_req, "onix-mesh-ext", 1).expect_err("v2 must deny");
    assert!(matches!(
        v2_err,
        ContinuityPortIssue::RegistryResolutionDenied(ref issues)
            if matches!(issues.as_slice(), [FabricPortIssue::UnsupportedVersion { requested, .. }] if requested == "v2")
    ));

    // Over-authorizing requirement (caller lacks Policy authority required by lease port) denies.
    let mut under_auth_req = continuity_port_requirement(MESH_LEASE_PORT_ID).expect("lease req");
    under_auth_req.allowed_authorities.retain(|auth| *auth != FabricAuthority::Policy);
    let over_err = router
        .bind_port(&registry, &under_auth_req, "onix-mesh-ext", 1)
        .expect_err("over-authorizing port must deny");
    assert!(matches!(
        over_err,
        ContinuityPortIssue::RegistryResolutionDenied(ref issues)
            if issues.contains(&FabricPortIssue::OverAuthorizingPort(FabricAuthority::Policy))
    ));

    // Valid bind succeeds.
    let valid_req = continuity_port_requirement(MESH_LEASE_PORT_ID).expect("lease req");
    router.bind_port(&registry, &valid_req, "onix-mesh-ext", 3).expect("valid bind");

    // Duplicate active binding from another generation denies AND preserves existing owner.
    let dup_err = router
        .bind_port(&registry, &valid_req, "rogue-ext", 4)
        .expect_err("duplicate active owner must deny");
    assert_eq!(dup_err, ContinuityPortIssue::DuplicateActiveBinding {
        port_id: MESH_LEASE_PORT_ID.to_string(),
        active_extension_id: "onix-mesh-ext".to_string(),
        active_generation: 3,
    });
    assert_eq!(
        router.active_binding(MESH_LEASE_PORT_ID).map(|b| (b.extension_id.as_str(), b.service_generation)),
        Some(("onix-mesh-ext", 3))
    );

    // Unbinding generation 3 fences generation <= 3 against stale re-bind.
    router
        .unbind_port(PortUnbindRequest {
            port_id: MESH_LEASE_PORT_ID,
            extension_id: "onix-mesh-ext",
            service_generation: 3,
        })
        .expect("unbind gen 3");
    assert_eq!(
        router.bind_port(&registry, &valid_req, "onix-mesh-ext", 3),
        Err(ContinuityPortIssue::StaleGeneration {
            port_id: MESH_LEASE_PORT_ID.to_string(),
            min_generation: 4,
            presented_generation: 3,
        })
    );
    router.bind_port(&registry, &valid_req, "onix-mesh-ext", 4).expect("strictly newer gen binds");
}

// r[verify molten.fabric_transport.continuity_workspace_workload_neutrality]
#[test]
fn handoff_port_definitions_remain_strictly_workload_neutral() {
    let source = concat!(include_str!("../continuity.rs"), include_str!("../continuity/catalog.rs"));
    for forbidden in [
        "wl_surface",
        "wayland_client",
        "gtk",
        "egui",
        "window_layout",
        "clipboard_mime",
        "ClipboardMime",
        "CompositorLayout",
    ] {
        assert!(!source.contains(forbidden), "forbidden workload token `{forbidden}` leaked into molten-core");
    }
}
