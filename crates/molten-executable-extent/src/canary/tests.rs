use super::*;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum StubPolicyOutcome {
    Admit,
    DenyWx,
    DenyProducer,
}

struct StubExtentPolicy(StubPolicyOutcome);

impl ShadowExtentPolicyPort for StubExtentPolicy {
    fn verify_wx_and_producer(
        &mut self,
        _service_id: &str,
        _semantic_code_ref: &str,
        _remeasured_extent_digest: &str,
    ) -> Result<(), ShadowExtentError> {
        match self.0 {
            StubPolicyOutcome::Admit => Ok(()),
            StubPolicyOutcome::DenyWx => Err(ShadowExtentError::WxEnforcementRequired),
            StubPolicyOutcome::DenyProducer => Err(ShadowExtentError::ProducerAdmissionDenied),
        }
    }
}

fn sample_request<'a>(declared_extent_digest: &'a str, extent_bytes: &'a [u8]) -> ShadowExtentStageRequest<'a> {
    ShadowExtentStageRequest {
        service_id: "svc-ledger",
        semantic_code_ref: "mantle:code:svc-ledger:v2",
        declared_extent_digest,
        extent_bytes,
    }
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn stages_valid_shadow_extent_and_rejects_tampering_or_missing_wx() -> Result<(), ShadowExtentError> {
    let payload = b"ELF-shadow-candidate-v2-bytes";
    let digest = blake3::hash(payload).to_hex().to_string();

    let receipt = stage_shadow_executable_extent(
        &sample_request(&digest, payload),
        &mut StubExtentPolicy(StubPolicyOutcome::Admit),
    )?;
    assert!(receipt.staged_for_shadow_only);
    assert_eq!(verify_shadow_extent_stage_receipt(&receipt), Ok(()));

    // Tampered payload fails remeasurement.
    let wrong_digest = blake3::hash(b"different").to_hex().to_string();
    assert_eq!(
        stage_shadow_executable_extent(
            &sample_request(&wrong_digest, payload),
            &mut StubExtentPolicy(StubPolicyOutcome::Admit),
        ),
        Err(ShadowExtentError::RemeasurementDigestMismatch {
            declared: wrong_digest,
            remeasured: digest.clone(),
        })
    );

    // Missing W^X fails closed via policy port.
    assert_eq!(
        stage_shadow_executable_extent(
            &sample_request(&digest, payload),
            &mut StubExtentPolicy(StubPolicyOutcome::DenyWx),
        ),
        Err(ShadowExtentError::WxEnforcementRequired)
    );

    // Denied producer fails closed via policy port.
    assert_eq!(
        stage_shadow_executable_extent(
            &sample_request(&digest, payload),
            &mut StubExtentPolicy(StubPolicyOutcome::DenyProducer),
        ),
        Err(ShadowExtentError::ProducerAdmissionDenied)
    );

    // Tampered receipt fails verification.
    let mut tampered = receipt;
    tampered.extent_byte_len += 1;
    assert!(matches!(
        verify_shadow_extent_stage_receipt(&tampered),
        Err(ShadowExtentError::ReceiptDigestMismatch { .. })
    ));
    Ok(())
}
