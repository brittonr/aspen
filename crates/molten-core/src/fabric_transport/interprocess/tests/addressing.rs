//! Endpoint export, import, and descriptor validation regressions.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn exact_endpoint_exports_imports_and_redacts_default_status() {
    let descriptor = descriptor();
    let listener = ready_listener();
    let exported = plan_endpoint_export(EndpointExportInput {
        profile: &profile(),
        protocol: &protocol(),
        descriptor: &descriptor,
        listener: &listener,
        admission: EndpointAdmissionState::fully_active(),
        observed_tick: OBSERVED_TICK,
    })
    .expect("endpoint export");
    assert_eq!(exported.descriptor, descriptor);
    assert_eq!(exported.status.locator_cohort_ref, LOCATOR_COHORT_REF);
    assert_eq!(exported.status.locator_classes, vec![EndpointLocatorClass::Ip, EndpointLocatorClass::Relay]);

    let dial = admit_endpoint_import(
        &profile(),
        &protocol(),
        &descriptor,
        &expected_binding(),
        EndpointAdmissionState::fully_active(),
    )
    .expect("endpoint import");
    assert_eq!(dial.public_endpoint_identity, ENDPOINT_IDENTITY);
    assert_eq!(dial.locators.len(), descriptor.locators.len());
    assert_eq!(dial.peer_context_ref, PEER_CONTEXT_REF);
}

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn endpoint_import_denies_exact_binding_validity_and_disclosure_mismatches() {
    let mut wrong_profile = expected_binding();
    wrong_profile.profile_id = "other-profile".to_string();
    let issues = admit_endpoint_import(
        &profile(),
        &protocol(),
        &descriptor(),
        &wrong_profile,
        EndpointAdmissionState::fully_active(),
    )
    .expect_err("wrong profile must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::ProfileIdentityMismatch));

    let mut wrong_peer = expected_binding();
    wrong_peer.peer_context_ref = CLEANUP_REF.to_string();
    let issues = admit_endpoint_import(
        &profile(),
        &protocol(),
        &descriptor(),
        &wrong_peer,
        EndpointAdmissionState::fully_active(),
    )
    .expect_err("wrong peer must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::PeerContextMismatch));

    let mut stale = expected_binding();
    stale.generation = STALE_GENERATION;
    let issues =
        admit_endpoint_import(&profile(), &protocol(), &descriptor(), &stale, EndpointAdmissionState::fully_active())
            .expect_err("stale generation must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::GenerationMismatch));

    let mut expired = expected_binding();
    expired.observed_tick = VALID_UNTIL_TICK;
    let issues =
        admit_endpoint_import(&profile(), &protocol(), &descriptor(), &expired, EndpointAdmissionState::fully_active())
            .expect_err("expired cohort must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::ValidityCohortExpired));

    let mut undisclosed = descriptor();
    undisclosed.disclosure.explicit_handoff_classes = vec![EndpointLocatorClass::Relay];
    let issues = validate_cross_process_endpoint(&profile(), &protocol(), &undisclosed)
        .expect_err("undeclared locator must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::UndeclaredLocatorClass));
}

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn endpoint_validation_denies_private_secret_handle_and_over_bound_inputs() {
    let mut private = descriptor();
    private.locators = vec![EndpointLocator {
        class: EndpointLocatorClass::Private,
        value: "private:127.0.0.1".to_string(),
    }];
    private.disclosure.explicit_handoff_classes = vec![EndpointLocatorClass::Private];
    let issues =
        validate_cross_process_endpoint(&profile(), &protocol(), &private).expect_err("private locator must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::PrivateLocatorDisclosure));

    let mut secret = descriptor();
    secret.locators[0].value = "ip:private-key-material".to_string();
    let issues = validate_cross_process_endpoint(&profile(), &protocol(), &secret)
        .expect_err("secret-bearing locator must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::SecretBearingLocator));

    let mut handle = descriptor();
    handle.locators[0].value = "ip:iroh::Endpoint".to_string();
    let issues = validate_cross_process_endpoint(&profile(), &protocol(), &handle).expect_err("raw handle must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::RawHandleLocator));

    let mut over_bound = descriptor();
    over_bound.resources.max_sessions = SESSION_LIMIT + 1;
    let issues = validate_cross_process_endpoint(&profile(), &protocol(), &over_bound)
        .expect_err("over-bound descriptor must deny");
    assert!(
        issues
            .iter()
            .any(|issue| matches!(issue, CrossProcessTransportIssue::ResourceBoundExceeded("max-sessions")))
    );
}

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn endpoint_validation_denies_malformed_duplicate_and_unredacted_descriptors() {
    let mut malformed = descriptor();
    malformed.schema = "molten.fabric.transport.cross-process-endpoint.v0".to_string();
    malformed.service_id.clear();
    malformed.locators.push(malformed.locators[0].clone());
    malformed.disclosure.default_readback_redacted = false;
    let issues = validate_cross_process_endpoint(&profile(), &protocol(), &malformed)
        .expect_err("malformed descriptor must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::EndpointSchemaMismatch));
    assert!(issues.contains(&CrossProcessTransportIssue::EmptyField("endpoint-service-id")));
    assert!(issues.contains(&CrossProcessTransportIssue::DuplicateLocator));
    assert!(issues.contains(&CrossProcessTransportIssue::DefaultReadbackNotRedacted));

    let mut missing_locator = descriptor();
    missing_locator.locators.clear();
    let issues = validate_cross_process_endpoint(&profile(), &protocol(), &missing_locator)
        .expect_err("missing locator must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::MissingLocator));
}

/// Imports the fixture descriptor against `expected` with fully active admission.
fn denied_import(expected: &ExpectedEndpointBinding, reason: &str) -> Vec<CrossProcessTransportIssue> {
    admit_endpoint_import(&profile(), &protocol(), &descriptor(), expected, EndpointAdmissionState::fully_active())
        .expect_err(reason)
}

// r[verify molten.fabric_transport.cross_process_endpoint]
// r[verify molten.fabric_transport.cross_process_validation]
#[test]
fn endpoint_import_denies_protocol_owner_endpoint_listener_and_revocation_mismatches() {
    let mut wrong_protocol = expected_binding();
    wrong_protocol.protocol_id = "wrong-protocol".to_string();
    wrong_protocol.alpn = "wrong/alpn/1".to_string();
    let issues = denied_import(&wrong_protocol, "wrong protocol must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::ProtocolIdentityMismatch));
    assert!(issues.contains(&CrossProcessTransportIssue::AlpnMismatch));

    let mut wrong_owner = expected_binding();
    wrong_owner.extension_id = "wrong-extension".to_string();
    wrong_owner.service_id = "wrong-service".to_string();
    let issues = denied_import(&wrong_owner, "wrong owner must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::ExtensionIdentityMismatch));
    assert!(issues.contains(&CrossProcessTransportIssue::ServiceIdentityMismatch));

    let mut wrong_endpoint = expected_binding();
    wrong_endpoint.public_endpoint_identity = "iroh:wrongendpoint234567".to_string();
    wrong_endpoint.listener_identity_ref = CLEANUP_REF.to_string();
    let issues = denied_import(&wrong_endpoint, "wrong endpoint identity must deny");
    assert!(issues.contains(&CrossProcessTransportIssue::EndpointIdentityMismatch));
    assert!(issues.contains(&CrossProcessTransportIssue::ListenerIdentityMismatch));

    for (admission, expected_issue) in [
        (
            EndpointAdmissionState {
                registration_active: false,
                ..EndpointAdmissionState::fully_active()
            },
            CrossProcessTransportIssue::RegistrationRevoked,
        ),
        (
            EndpointAdmissionState {
                transport_capability_active: false,
                ..EndpointAdmissionState::fully_active()
            },
            CrossProcessTransportIssue::TransportCapabilityRevoked,
        ),
        (
            EndpointAdmissionState {
                protocol_capability_active: false,
                ..EndpointAdmissionState::fully_active()
            },
            CrossProcessTransportIssue::ProtocolCapabilityRevoked,
        ),
        (
            EndpointAdmissionState {
                profile_active: false,
                ..EndpointAdmissionState::fully_active()
            },
            CrossProcessTransportIssue::ProfileRevoked,
        ),
    ] {
        let issues = admit_endpoint_import(&profile(), &protocol(), &descriptor(), &expected_binding(), admission)
            .expect_err("revoked admission must deny");
        assert!(issues.contains(&expected_issue));
    }
}
