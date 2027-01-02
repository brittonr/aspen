//! Individual fail-closed admission checks for `molten-fabric-wit-rpc-v1`.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

pub(super) fn validate_profile(profile_id: &str) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    if let Err(denial) = crate::component::retired::reject_rpc_profile(profile_id) {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::RetiredProfileDenied,
            alloc::format!("{denial}"),
        ));
    }
    if profile_id != crate::witrpc::PROFILE_ID {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::InvalidProfile,
            alloc::format!("expected RPC profile {}, got {profile_id}", crate::witrpc::PROFILE_ID),
        ));
    }
    Ok(())
}

pub(super) fn validate_transport(
    transport: &crate::witrpc::model::TransportProvenance,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    match transport {
        crate::witrpc::model::TransportProvenance::RemoteQuic {
            alpn,
            stream_discriminator,
            caller_endpoint_id,
            callee_endpoint_id,
            session_ref,
            generation: _,
            is_zero_rtt,
        } => {
            if alpn != crate::witrpc::ALPN {
                return Err(super::build_denial_receipt(
                    crate::witrpc::model::DenialClass::CrossAlpnDispatchDenied,
                    alloc::format!("cross-ALPN dispatch denied: expected {}, got {alpn}", crate::witrpc::ALPN),
                ));
            }
            if *stream_discriminator != crate::witrpc::STREAM_DISCRIMINATOR {
                return Err(super::build_denial_receipt(
                    crate::witrpc::model::DenialClass::InvalidStreamDiscriminator,
                    "stream discriminator must equal MWR1",
                ));
            }
            if *is_zero_rtt {
                return Err(super::build_denial_receipt(
                    crate::witrpc::model::DenialClass::ZeroRttDenied,
                    "0-RTT streams are denied; authenticated 1-RTT QUIC handshake is required",
                ));
            }
            if caller_endpoint_id.trim().is_empty()
                || callee_endpoint_id.trim().is_empty()
                || !crate::refs::valid_content_ref(session_ref)
            {
                return Err(super::build_denial_receipt(
                    crate::witrpc::model::DenialClass::InvalidEvidenceRef,
                    "remote QUIC provenance requires non-empty endpoints and canonical session_ref",
                ));
            }
            Ok(())
        }
        crate::witrpc::model::TransportProvenance::LocalInProcess {
            caller_instance_id,
            callee_instance_id,
            channel_ref,
            generation: _,
        } => {
            if caller_instance_id.trim().is_empty()
                || callee_instance_id.trim().is_empty()
                || !crate::refs::valid_content_ref(channel_ref)
            {
                return Err(super::build_denial_receipt(
                    crate::witrpc::model::DenialClass::InvalidEvidenceRef,
                    "local transport provenance requires non-empty instance IDs and canonical channel_ref",
                ));
            }
            Ok(())
        }
    }
}

pub(super) fn validate_codec(
    codec: crate::witrpc::model::WireCodecKind,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    match codec {
        crate::witrpc::model::WireCodecKind::CanonicalPreservesDualIdentity => Ok(()),
        crate::witrpc::model::WireCodecKind::Postcard | crate::witrpc::model::WireCodecKind::RawUnverified => {
            Err(super::build_denial_receipt(
                crate::witrpc::model::DenialClass::UnsupportedCodec,
                alloc::format!(
                    "wire codec {} is denied; canonical Preserves dual identity is required",
                    codec.as_str()
                ),
            ))
        }
    }
}

pub(super) fn validate_bundle(
    role: &str,
    bundle: &crate::witrpc::model::BundleBinding,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    let Some(bundle_ref) = &bundle.mantle_bundle_ref else {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::LooseArtifactDenied,
            alloc::format!("{role} component lacks a verified Mantle materialization bundle ref"),
        ));
    };
    if !bundle.is_mantle_materialized {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::LooseArtifactDenied,
            alloc::format!("{role} loose non-Mantle component bytes are denied"),
        ));
    }
    if !crate::refs::valid_content_ref(&bundle.component_ref)
        || !crate::refs::valid_content_ref(&bundle.wit_ref)
        || !crate::refs::valid_content_ref(bundle_ref)
    {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::InvalidEvidenceRef,
            alloc::format!("{role} bundle binding carries a non-canonical blake3 ref"),
        ));
    }
    debug_assert!(bundle.is_mantle_materialized);
    debug_assert!(crate::refs::valid_content_ref(bundle_ref));
    Ok(())
}

pub(super) fn validate_method_scope(
    scope: &crate::witrpc::model::MethodScope,
    admitted_methods: &[alloc::string::String],
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    match scope.call_shape {
        crate::witrpc::model::CallShape::DeclaredUnary => {}
        crate::witrpc::model::CallShape::UndeclaredStream
        | crate::witrpc::model::CallShape::UndeclaredFuture
        | crate::witrpc::model::CallShape::ImplicitCancellation => {
            return Err(super::build_denial_receipt(
                crate::witrpc::model::DenialClass::UndeclaredCallShape,
                alloc::format!("call shape {} is denied fail-closed", scope.call_shape.as_str()),
            ));
        }
    }
    if scope.wit_package.trim().is_empty()
        || scope.wit_interface.trim().is_empty()
        || scope.method_name.trim().is_empty()
    {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::UnadmittedMethod,
            "WIT package, interface, and method name must be non-empty",
        ));
    }
    let qualified = alloc::format!("{}/{}.{}", scope.wit_package, scope.wit_interface, scope.method_name);
    if !admitted_methods.iter().any(|allowed| allowed == &qualified) {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::UnadmittedMethod,
            alloc::format!("WIT method {qualified} is not in the admitted method allowlist"),
        ));
    }
    debug_assert_eq!(scope.call_shape, crate::witrpc::model::CallShape::DeclaredUnary);
    debug_assert!(!qualified.is_empty());
    Ok(())
}

pub(super) fn validate_authority(
    authority: &crate::witrpc::model::AuthorityBinding,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    if authority.is_revoked || authority.is_expired {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::AuthorityDenied,
            "UCAN authority grant is revoked or expired",
        ));
    }
    let has_valid_authority_refs = [
        &authority.policy_ref,
        &authority.ucan_token_ref,
        &authority.holder_signature_ref,
        &authority.nonce_ref,
    ]
    .into_iter()
    .all(|reference| crate::refs::valid_content_ref(reference));
    if !has_valid_authority_refs {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::InvalidEvidenceRef,
            "authority binding requires canonical blake3 refs for policy, token, holder signature, and nonce",
        ));
    }
    debug_assert!(!authority.is_revoked);
    debug_assert!(!authority.is_expired);
    Ok(())
}

pub(super) fn validate_resources(
    resources: &crate::witrpc::model::ResourceBinding,
    request_identity: &crate::witrpc::model::DualPayloadIdentity,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    if !crate::refs::valid_content_ref(&resources.resource_ref)
        || !crate::refs::valid_content_ref(&request_identity.wit_wire_digest_ref)
        || !crate::refs::valid_content_ref(&request_identity.preserves_ref)
    {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::InvalidEvidenceRef,
            "resource binding and dual request identity require canonical blake3 refs",
        ));
    }
    if resources.max_request_bytes == 0 || resources.max_response_bytes == 0 || resources.max_fuel == 0 {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::ResourceLimitDenied,
            "resource limits must be strictly positive",
        ));
    }
    if request_identity.payload_bytes > resources.max_request_bytes {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::ResourceLimitDenied,
            alloc::format!(
                "request payload ({} bytes) exceeds max_request_bytes ({})",
                request_identity.payload_bytes,
                resources.max_request_bytes
            ),
        ));
    }
    debug_assert!(resources.max_fuel > 0);
    debug_assert!(request_identity.payload_bytes <= resources.max_request_bytes);
    Ok(())
}

pub(super) fn validate_delivery(
    delivery: &crate::witrpc::model::DeliveryBinding,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    if delivery.delivery_mode.trim().is_empty()
        || delivery.logical_deadline_ms == 0
        || delivery.max_concurrent_streams == 0
    {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::DeliveryContractDenied,
            "delivery binding requires non-empty mode, positive logical deadline, and positive stream bound",
        ));
    }
    Ok(())
}

pub(super) fn validate_retry_dedup(
    retry_dedup: &crate::witrpc::model::RetryDedupContext,
) -> core::result::Result<(), crate::witrpc::model::DenialReceipt> {
    if retry_dedup.max_automatic_retries != 0 {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::RetryPolicyDenied,
            "automatic retries must be 0; post-dispatch failures project Uncertain without silent retry",
        ));
    }
    if retry_dedup.operation_id.trim().is_empty()
        || retry_dedup.invocation_id.trim().is_empty()
        || !crate::refs::valid_content_ref(&retry_dedup.dedup_key_ref)
    {
        return Err(super::build_denial_receipt(
            crate::witrpc::model::DenialClass::InvalidEvidenceRef,
            "retry/dedup context requires operation_id, invocation_id, and canonical dedup_key_ref",
        ));
    }
    Ok(())
}
