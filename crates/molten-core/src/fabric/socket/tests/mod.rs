mod workspace;

use crate::fabric::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const CONFORMANCE_REF: &str = "blake3:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const TRANSPORT_PORT_ID: &str = "molten.fabric.transport.session";
const TRANSPORT_VERSION: &str = "v1";
const LIVE_PROFILE: &str = "iroh-live-v1";
const OTHER_PROFILE: &str = "unreviewed-fallback-v1";
const SEND_OPERATION: &str = "send-envelope";
const INPUT_SCHEMA: &str = "molten.fabric.transport-send.v1";
const OUTPUT_SCHEMA: &str = "molten.fabric.transport-outcome.v1";

fn valid_descriptor() -> FabricPortDescriptor {
    FabricPortDescriptor {
        schema: FABRIC_PORT_DESCRIPTOR_SCHEMA.to_string(),
        port_id: TRANSPORT_PORT_ID.to_string(),
        version: TRANSPORT_VERSION.to_string(),
        class: FabricPortClass::Transport,
        operation_classes: vec![SEND_OPERATION.to_string()],
        input_schema_refs: vec![INPUT_SCHEMA.to_string()],
        output_schema_refs: vec![OUTPUT_SCHEMA.to_string()],
        authority_requirements: vec![FabricAuthority::Transport],
        resource_requirements: vec![FabricResource::NetworkBytes, FabricResource::Concurrency],
        determinism: DeterminismClass::ExternalEffect,
        replay: ReplayClass::RecordedEffectRequired,
        implementation_profile: LIVE_PROFILE.to_string(),
        conformance_refs: vec![CONFORMANCE_REF.to_string()],
        non_claims: REQUIRED_FABRIC_NON_CLAIMS.to_vec(),
        enabled: true,
    }
}

fn valid_requirement() -> FabricPortRequirement {
    FabricPortRequirement {
        port_id: TRANSPORT_PORT_ID.to_string(),
        version: TRANSPORT_VERSION.to_string(),
        class: FabricPortClass::Transport,
        operation_classes: vec![SEND_OPERATION.to_string()],
        input_schema_refs: vec![INPUT_SCHEMA.to_string()],
        output_schema_refs: vec![OUTPUT_SCHEMA.to_string()],
        allowed_authorities: vec![FabricAuthority::Transport],
        available_resources: vec![FabricResource::Concurrency, FabricResource::NetworkBytes],
        expected_determinism: DeterminismClass::ExternalEffect,
        expected_replay: ReplayClass::RecordedEffectRequired,
        expected_profile: LIVE_PROFILE.to_string(),
    }
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn compatible_unique_port_resolves_exact_reviewed_profile() {
    let registry = build_fabric_port_registry(&[valid_descriptor()]).expect("valid registry");
    let binding = resolve_fabric_port_binding(&registry, &valid_requirement()).expect("compatible binding");

    assert_eq!(registry.descriptors().len(), 1);
    assert_eq!(binding.key.port_id, TRANSPORT_PORT_ID);
    assert_eq!(binding.key.version, TRANSPORT_VERSION);
    assert_eq!(binding.implementation_profile, LIVE_PROFILE);
    assert_eq!(binding.conformance_refs, vec![CONFORMANCE_REF.to_string()]);
    assert_eq!(binding.non_claims, REQUIRED_FABRIC_NON_CLAIMS);
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn registry_rejects_duplicate_port_keys_even_when_profiles_differ() {
    let first = valid_descriptor();
    let mut second = valid_descriptor();
    second.implementation_profile = OTHER_PROFILE.to_string();

    let issues = build_fabric_port_registry(&[first, second]).expect_err("duplicate key must deny");

    assert!(issues.contains(&FabricPortIssue::DuplicatePort(FabricPortKey {
        port_id: TRANSPORT_PORT_ID.to_string(),
        version: TRANSPORT_VERSION.to_string(),
    })));
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn resolution_rejects_unknown_port_and_unsupported_version_without_fallback() {
    let registry = build_fabric_port_registry(&[valid_descriptor()]).expect("valid registry");
    let mut unknown = valid_requirement();
    unknown.port_id = "molten.fabric.unknown".to_string();
    assert_eq!(
        resolve_fabric_port_binding(&registry, &unknown),
        Err(vec![FabricPortIssue::UnknownPort("molten.fabric.unknown".to_string())])
    );

    let mut unsupported = valid_requirement();
    unsupported.version = "v2".to_string();
    assert_eq!(
        resolve_fabric_port_binding(&registry, &unsupported),
        Err(vec![FabricPortIssue::UnsupportedVersion {
            port_id: TRANSPORT_PORT_ID.to_string(),
            requested: "v2".to_string(),
            available: vec![TRANSPORT_VERSION.to_string()],
        }])
    );
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn resolution_rejects_profile_substitution_over_authority_and_disabled_port() {
    let mut descriptor = valid_descriptor();
    descriptor.authority_requirements.push(FabricAuthority::ProtocolOwnership);
    descriptor.enabled = false;
    let registry = build_fabric_port_registry(&[descriptor]).expect("well-formed disabled descriptor");
    let mut requirement = valid_requirement();
    requirement.expected_profile = OTHER_PROFILE.to_string();

    let issues = resolve_fabric_port_binding(&registry, &requirement).expect_err("incompatible port must deny");

    assert!(issues.contains(&FabricPortIssue::DisabledPort(FabricPortKey {
        port_id: TRANSPORT_PORT_ID.to_string(),
        version: TRANSPORT_VERSION.to_string(),
    })));
    assert!(issues.contains(&FabricPortIssue::OverAuthorizingPort(FabricAuthority::ProtocolOwnership)));
    assert!(issues.contains(&FabricPortIssue::SilentProfileSubstitution {
        expected: OTHER_PROFILE.to_string(),
        actual: LIVE_PROFILE.to_string(),
    }));
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn registry_rejects_malformed_conformance_refs_and_missing_non_claims() {
    let mut descriptor = valid_descriptor();
    descriptor.conformance_refs = vec!["sha256:not-canonical".to_string()];
    descriptor.non_claims.retain(|claim| *claim != FabricNonClaim::ProtocolCompatibility);

    let issues = build_fabric_port_registry(&[descriptor]).expect_err("malformed descriptor must deny");

    assert!(issues.contains(&FabricPortIssue::MalformedConformanceRef("sha256:not-canonical".to_string())));
    assert!(issues.contains(&FabricPortIssue::MissingNonClaim(FabricNonClaim::ProtocolCompatibility)));
}

fn transport_key() -> FabricPortKey {
    FabricPortKey {
        port_id: TRANSPORT_PORT_ID.to_string(),
        version: TRANSPORT_VERSION.to_string(),
    }
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn registry_issues_keep_descriptor_then_duplicate_order() {
    let mut malformed = valid_descriptor();
    malformed.version = String::new();
    malformed.conformance_refs = vec![CONFORMANCE_REF.to_string(), CONFORMANCE_REF.to_string()];
    malformed.non_claims.retain(|claim| *claim != FabricNonClaim::ProtocolCompatibility);

    assert_eq!(
        build_fabric_port_registry(&[malformed, valid_descriptor(), valid_descriptor()]),
        Err(vec![
            FabricPortIssue::EmptyField("version"),
            FabricPortIssue::DuplicateFieldValue("conformance-refs"),
            FabricPortIssue::MissingNonClaim(FabricNonClaim::ProtocolCompatibility),
            FabricPortIssue::DuplicatePort(transport_key()),
        ])
    );
}

// r[verify molten.fabric_boundary.port_registry]
#[test]
fn binding_issues_keep_compatibility_check_order() {
    let mut descriptor = valid_descriptor();
    descriptor.authority_requirements.push(FabricAuthority::ProtocolOwnership);
    descriptor.enabled = false;
    let registry = build_fabric_port_registry(&[descriptor]).expect("well-formed disabled descriptor");
    let mut requirement = valid_requirement();
    requirement.operation_classes.push("receive-envelope".to_string());
    requirement.expected_replay = ReplayClass::Recompute;
    requirement.expected_profile = OTHER_PROFILE.to_string();

    assert_eq!(
        resolve_fabric_port_binding(&registry, &requirement),
        Err(vec![
            FabricPortIssue::DisabledPort(transport_key()),
            FabricPortIssue::MissingOperation("receive-envelope".to_string()),
            FabricPortIssue::OverAuthorizingPort(FabricAuthority::ProtocolOwnership),
            FabricPortIssue::ReplayMismatch {
                expected: ReplayClass::Recompute,
                actual: ReplayClass::RecordedEffectRequired,
            },
            FabricPortIssue::SilentProfileSubstitution {
                expected: OTHER_PROFILE.to_string(),
                actual: LIVE_PROFILE.to_string(),
            },
        ])
    );
}
