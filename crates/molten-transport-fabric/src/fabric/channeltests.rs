use super::*;

const CONFORMANCE_REF: &str = "blake3:2222222222222222222222222222222222222222222222222222222222222222";
const PEER_TILE: &str = "tile-desktop";

// r[verify molten.fabric_transport.continuity_workspace_port_registry]
// r[verify molten.fabric_transport.continuity_workspace_workload_neutrality]
#[test]
fn canonical_continuity_binding_projects_iroh_mesh_pool_v2_and_admits_canonical_packed_frames() {
    let mut policy = ContinuityHostPolicy::default_off();
    policy.enable_port(CONTINUITY_DATASPACE_PORT_ID).expect("enable dataspace");
    let mut router = ContinuityPortRouter::new();
    let req = continuity_port_requirement(CONTINUITY_DATASPACE_PORT_ID).expect("dataspace requirement");

    let bound = resolve_canonical_continuity_port_binding(&mut router, ContinuityPortBindInput {
        policy: &policy,
        conformance_ref: CONFORMANCE_REF,
        requirement: &req,
        extension_id: "onix-mesh-ext",
        service_generation: 11,
    })
    .expect("canonical continuity binding");

    assert!(bound.port_binding.descriptor_ref.starts_with("blake3:"));
    assert!(bound.port_binding.registry_ref.starts_with("blake3:"));
    assert!(bound.port_binding.binding_ref.starts_with("blake3:"));
    assert!(bound.wire_receipt_ref.starts_with("blake3:"));
    let wire_text = molten_preserves_shell::to_text(&bound.wire_receipt_value).expect("wire receipt text");
    assert!(wire_text.contains(IROH_MESH_POOL_ALPN));
    assert!(wire_text.contains(CONTINUITY_DATASPACE_PORT_ID));
    assert!(wire_text.contains("no-ui-widgets-in-aspen"));

    let payload =
        molten_preserves_core::build::record("ClipboardAssertion", vec![molten_preserves_core::build::string(
            "opaque-payload-ref",
        )]);
    let raw = molten_preserves_core::writer::encode_canonical(&payload);
    let expected = continuity_frame_digest(CONTINUITY_DATASPACE_PORT_ID, &raw).expect("digest");
    let admitted = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: PEER_TILE,
        port_id: CONTINUITY_DATASPACE_PORT_ID,
        service_generation: 11,
        raw_packed_bytes: &raw,
        expected_digest: Some(&expected),
    })
    .expect("canonical packed frame admits");
    assert_eq!(admitted.authenticated_peer_id, PEER_TILE);
    assert_eq!(admitted.alpn, IROH_MESH_POOL_ALPN);
    assert_eq!(admitted.digest_ref, expected);
    assert_eq!(admitted.payload, payload);

    // Unauthenticated (empty) peer identity denies fail-closed before dispatch.
    let unauth = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: "",
        port_id: CONTINUITY_DATASPACE_PORT_ID,
        service_generation: 11,
        raw_packed_bytes: &raw,
        expected_digest: Some(&expected),
    })
    .expect_err("unauthenticated peer must deny");
    assert_eq!(unauth.reason, ContinuityFrameDenialReason::UnauthenticatedPeer);
}

// r[verify molten.fabric_transport.continuity_workspace_port_registry]
#[test]
fn noncanonical_annotated_trailing_and_oversized_frames_deny_before_delivery() {
    let mut policy = ContinuityHostPolicy::default_off();
    policy.enable_port(MESH_DROP_PORT_ID).expect("enable drop");
    policy.enable_port(MESH_LENS_PORT_ID).expect("enable lens");
    let mut router = ContinuityPortRouter::new();
    let drop_req = continuity_port_requirement(MESH_DROP_PORT_ID).expect("drop req");
    let lens_req = continuity_port_requirement(MESH_LENS_PORT_ID).expect("lens req");
    resolve_canonical_continuity_port_binding(&mut router, ContinuityPortBindInput {
        policy: &policy,
        conformance_ref: CONFORMANCE_REF,
        requirement: &drop_req,
        extension_id: "onix-mesh",
        service_generation: 1,
    })
    .expect("bind drop");
    resolve_canonical_continuity_port_binding(&mut router, ContinuityPortBindInput {
        policy: &policy,
        conformance_ref: CONFORMANCE_REF,
        requirement: &lens_req,
        extension_id: "onix-mesh",
        service_generation: 1,
    })
    .expect("bind lens");

    // 1. Annotated Preserves bytes (0x85 prefix) deny.
    let inner = molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::string("drop-root"));
    let mut annotated = vec![0x85];
    annotated.extend_from_slice(&molten_preserves_core::writer::encode_canonical(
        &molten_preserves_core::build::string("ann"),
    ));
    annotated.extend_from_slice(&inner);
    let ann_err = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: PEER_TILE,
        port_id: MESH_DROP_PORT_ID,
        service_generation: 1,
        raw_packed_bytes: &annotated,
        expected_digest: None,
    })
    .expect_err("annotated frame must deny");
    assert_eq!(ann_err.reason, ContinuityFrameDenialReason::NonCanonicalOrOversizedPreserves);
    assert!(ann_err.receipt_ref.starts_with("blake3:"));

    // 2. Trailing bytes deny.
    let mut trailing = inner.clone();
    trailing.push(0x80);
    let trail_err = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: PEER_TILE,
        port_id: MESH_DROP_PORT_ID,
        service_generation: 1,
        raw_packed_bytes: &trailing,
        expected_digest: None,
    })
    .expect_err("trailing bytes must deny");
    assert_eq!(trail_err.reason, ContinuityFrameDenialReason::NonCanonicalOrOversizedPreserves);

    // 3. Oversized payload exceeding lens max_frame_bytes denies.
    let max_frame_bytes = continuity_port_wire_spec(MESH_LENS_PORT_ID).expect("lens").ceilings.max_frame_bytes;
    let oversized_len = usize::try_from(max_frame_bytes).expect("max_frame_bytes fits in usize").saturating_add(16);
    let oversized_val = molten_preserves_core::model::PackedValue::ByteString(vec![0x42; oversized_len]);
    let oversized_bytes = molten_preserves_core::writer::encode_canonical(&oversized_val);
    let size_err = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: PEER_TILE,
        port_id: MESH_LENS_PORT_ID,
        service_generation: 1,
        raw_packed_bytes: &oversized_bytes,
        expected_digest: None,
    })
    .expect_err("oversized payload must deny");
    assert_eq!(size_err.reason, ContinuityFrameDenialReason::NonCanonicalOrOversizedPreserves);

    // 4. Excessive nesting depth denies.
    let mut deep = molten_preserves_core::build::string("leaf");
    for _ in 0..20 {
        deep = molten_preserves_core::build::sequence(vec![deep]);
    }
    let deep_bytes = molten_preserves_core::writer::encode_canonical(&deep);
    let depth_err = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: PEER_TILE,
        port_id: MESH_LENS_PORT_ID,
        service_generation: 1,
        raw_packed_bytes: &deep_bytes,
        expected_digest: None,
    })
    .expect_err("over-deep frame must deny");
    assert_eq!(depth_err.reason, ContinuityFrameDenialReason::NonCanonicalOrOversizedPreserves);

    // 5. Uppercase or mismatched digest denies.
    let uppercase = "blake3:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    let digest_err = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
        authenticated_peer_id: PEER_TILE,
        port_id: MESH_DROP_PORT_ID,
        service_generation: 1,
        raw_packed_bytes: &inner,
        expected_digest: Some(uppercase),
    })
    .expect_err("uppercase digest must deny");
    assert_eq!(digest_err.reason, ContinuityFrameDenialReason::MalformedContentDigest);
}

// r[verify molten.fabric_transport.continuity_workspace_workload_neutrality]
#[test]
fn default_off_router_emits_canonical_denial_receipt_for_unsolicited_frames() {
    let router = ContinuityPortRouter::new();
    let payload = molten_preserves_core::writer::encode_canonical(&molten_preserves_core::build::string("unsolicited"));
    for port_id in CONTINUITY_WORKSPACE_PORT_IDS {
        let denial = preflight_continuity_frame(&router, ContinuityFramePreflightInput {
            authenticated_peer_id: PEER_TILE,
            port_id,
            service_generation: 1,
            raw_packed_bytes: &payload,
            expected_digest: None,
        })
        .expect_err("unsolicited frame on default-off port must deny");
        assert_eq!(denial.reason, ContinuityFrameDenialReason::UnsolicitedPortFrame);
        assert!(denial.receipt_ref.starts_with("blake3:"));
        let text = molten_preserves_shell::to_text(&denial.value).expect("denial text");
        assert!(text.contains("denied-before-delivery"));
    }
}
