use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

// r[verify molten.content_store_adapter.verify_before_available]
// r[verify molten.content_store_adapter.partial_state]
#[test]
fn verification_advances_in_order_and_corruption_never_becomes_available() {
    let profile = profile();
    let manifest = manifest();
    let command = command(ContentOperation::Get);
    let state = begin_partial_state(&profile, &manifest, &command, GENERATION_ONE, None).expect("initial state");
    assert!(!content_is_available(&manifest, &state));
    let first = ContentChunkObservation {
        operation_ref: command.operation_ref.clone(),
        manifest_ref: manifest.manifest_ref.clone(),
        sequence: 0,
        chunk_ref: manifest.chunks[0].chunk_ref.clone(),
        position: 0,
        observed_content_ref: manifest.chunks[0].chunk_ref.clone(),
        observed_length_bytes: CHUNK_LENGTH,
    };
    let state = apply_chunk_observation(&profile, &manifest, &state, &first).expect("first chunk");
    assert_eq!(state.terminal, ContentTerminal::Streaming);
    let mut corrupt = first;
    corrupt.sequence = 1;
    corrupt.chunk_ref = manifest.chunks[1].chunk_ref.clone();
    corrupt.position = 1;
    corrupt.observed_content_ref = test_ref("corrupt");
    assert!(
        apply_chunk_observation(&profile, &manifest, &state, &corrupt)
            .expect_err("corruption denied")
            .contains(&ContentIssue::CorruptChunk(manifest.chunks[1].chunk_ref.clone()))
    );
    assert!(!content_is_available(&manifest, &state));
}

// r[verify molten.content_store_adapter.partial_state]
#[test]
fn verified_partial_state_resumes_and_disconnect_is_uncertain() {
    let profile = profile();
    let manifest = manifest();
    let command = command(ContentOperation::Get);
    let state = begin_partial_state(&profile, &manifest, &command, GENERATION_ONE, None).expect("initial state");
    let first = ContentChunkObservation {
        operation_ref: command.operation_ref.clone(),
        manifest_ref: manifest.manifest_ref.clone(),
        sequence: 0,
        chunk_ref: manifest.chunks[0].chunk_ref.clone(),
        position: 0,
        observed_content_ref: manifest.chunks[0].chunk_ref.clone(),
        observed_length_bytes: CHUNK_LENGTH,
    };
    let partial = apply_chunk_observation(&profile, &manifest, &state, &first).expect("partial");
    let resumed = begin_partial_state(&profile, &manifest, &command, GENERATION_ONE, Some(&partial)).expect("resume");
    assert_eq!(resumed.missing_chunk_refs, vec![manifest.chunks[1].chunk_ref.clone()]);
    assert_eq!(
        classify_content_failure(
            &profile,
            &resumed,
            ContentFailure::TransportDisconnected,
            ContentFailureContext::default(),
        )
        .expect("disconnect outcome")
        .terminal,
        ContentTerminal::Uncertain
    );

    let mut stale = resumed;
    stale.generation += 1;
    assert!(begin_partial_state(&profile, &manifest, &command, GENERATION_ONE, Some(&stale)).is_err());
}

#[test]
fn object_storage_is_a_distinct_adapter_class_wire_name() {
    assert_eq!(ContentAdapterClass::ObjectStorage.as_str(), "object-storage");
    assert_ne!(ContentAdapterClass::ObjectStorage, ContentAdapterClass::IrohBlobs);
}

// r[verify molten.content_store_adapter.partial_state]
#[test]
fn provider_throttle_is_retryable_and_put_disconnect_tracks_remote_acknowledgement() {
    let profile = profile();
    let manifest = manifest();
    let command = command(ContentOperation::Put);
    let state = begin_partial_state(&profile, &manifest, &command, GENERATION_ONE, None).expect("put state");

    let throttled =
        classify_content_failure(&profile, &state, ContentFailure::ProviderThrottle, ContentFailureContext::default())
            .expect("throttle outcome");
    assert_eq!(throttled.terminal, ContentTerminal::Retryable);
    assert_eq!(throttled.failure, Some(ContentFailure::ProviderThrottle));
    assert_eq!(ContentFailure::ProviderThrottle.as_str(), "provider-throttle");

    let before_acknowledgement =
        classify_content_failure(&profile, &state, ContentFailure::TransportDisconnected, ContentFailureContext {
            remote_put_acknowledged: false,
        })
        .expect("unacknowledged put disconnect");
    assert_eq!(before_acknowledgement.terminal, ContentTerminal::Retryable);

    let after_acknowledgement =
        classify_content_failure(&profile, &state, ContentFailure::TransportDisconnected, ContentFailureContext {
            remote_put_acknowledged: true,
        })
        .expect("acknowledged put disconnect");
    assert_eq!(after_acknowledgement.terminal, ContentTerminal::Uncertain);
}

// r[verify molten.content_store_adapter.streaming_bounds]
#[test]
fn tier_recovery_capacity_is_independent_and_fails_closed() {
    let budget = ContentTierRecoveryBudget {
        max_local_tier_bytes: 64 * 1024 * 1024 * 1024,
        minimum_verified_bytes_per_second: 1024 * 1024 * 1024,
        max_rebuild_seconds: 64,
    };
    assert_eq!(budget.validate(), Ok(()));
    assert_eq!(
        ContentTierRecoveryBudget {
            max_rebuild_seconds: 63,
            ..budget
        }
        .validate(),
        Err(ContentIssue::TotalBytesExceeded)
    );
    assert_eq!(
        ContentTierRecoveryBudget {
            minimum_verified_bytes_per_second: 0,
            ..budget
        }
        .validate(),
        Err(ContentIssue::ZeroBound("local-tier-recovery"))
    );
    assert_eq!(
        ContentTierRecoveryBudget {
            minimum_verified_bytes_per_second: u64::MAX,
            ..budget
        }
        .validate(),
        Err(ContentIssue::ArithmeticOverflow)
    );
}

// r[verify molten.content_store_adapter.identity_boundary]
#[test]
fn repeated_chunk_refs_preserve_order_without_changing_manifest_identity() {
    let profile = profile();
    let mut manifest = manifest();
    manifest.chunks[1].chunk_ref = manifest.chunks[0].chunk_ref.clone();
    assert!(validate_manifest_descriptor(&manifest).is_empty());
    let command = command(ContentOperation::Get);
    let mut command = ContentCommand {
        manifest_ref: manifest.manifest_ref.clone(),
        ..command
    };
    command.expected_chunks = manifest.chunks.len();
    let state = begin_partial_state(&profile, &manifest, &command, GENERATION_ONE, None).expect("repeated state");
    assert_eq!(state.missing_chunk_refs.len(), manifest.chunks.len());
}

// r[verify molten.content_store_adapter.retention_boundary]
#[test]
fn protection_handles_pins_and_unprotect_never_grant_read_or_delete_authority() {
    assert_eq!(backend_protection_effect_grants_authority(), ContentAuthorityDecision::Deny);
    assert_eq!(admit_content_read(None), ContentAuthorityDecision::Deny);
    assert_eq!(admit_content_deletion(None), ContentAuthorityDecision::Deny);
    let authority = ContentProtectionAuthority {
        schema: CONTENT_PROTECTION_AUTHORITY_SCHEMA.to_string(),
        operation_ref: test_ref("authority-operation"),
        manifest_ref: manifest().manifest_ref,
        retention_policy_ref: test_ref("retention-policy"),
        canonical_pin_ref: Some(test_ref("pin")),
        read_authority_ref: None,
        deletion_gate_ref: Some(test_ref("deletion-gate")),
    };
    assert_eq!(admit_content_read(Some(&authority)), ContentAuthorityDecision::Deny);
    assert_eq!(admit_content_deletion(Some(&authority)), ContentAuthorityDecision::Deny);
}
