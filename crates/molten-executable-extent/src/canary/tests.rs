use super::*;

#[derive(Clone, Copy)]
#[octet::sealed_enum]
enum StubPolicyOutcome {
    Admit,
    DenyWx,
    DenyProducer,
}

struct StubStagePolicy(StubPolicyOutcome);

impl ShadowExtentPolicyPort for StubStagePolicy {
    fn verify_wx_and_producer(
        &mut self,
        _service_id: &str,
        _semantic_code_ref: &str,
        _remeasured_extent_digest: &str,
    ) -> Result<(), ShadowStageError> {
        match self.0 {
            StubPolicyOutcome::Admit => Ok(()),
            StubPolicyOutcome::DenyWx => Err(ShadowStageError::WxEnforcementRequired),
            StubPolicyOutcome::DenyProducer => Err(ShadowStageError::ProducerAdmissionDenied),
        }
    }
}

fn sample_request<'a>(declared_extent_digest: &'a str, extent_bytes: &'a [u8]) -> ShadowStageRequest<'a> {
    ShadowStageRequest {
        service_id: "svc-ledger",
        semantic_code_ref: "mantle:code:svc-ledger:v2",
        declared_extent_digest,
        extent_bytes,
    }
}

#[test]
// r[verify aspen.w9.shadow_live_upgrade]
fn stages_valid_shadow_payload_and_rejects_tampering_or_missing_wx() -> Result<(), ShadowStageError> {
    let payload = b"ELF-shadow-candidate-v2-bytes";
    let digest = blake3::hash(payload).to_hex().to_string();

    let receipt =
        stage_shadow_payload(&sample_request(&digest, payload), &mut StubStagePolicy(StubPolicyOutcome::Admit))?;
    assert!(receipt.staged_for_shadow_only);
    assert_eq!(verify_shadow_stage_receipt(&receipt), Ok(()));

    // Tampered payload fails remeasurement.
    let wrong_digest = blake3::hash(b"different").to_hex().to_string();
    assert_eq!(
        stage_shadow_payload(&sample_request(&wrong_digest, payload), &mut StubStagePolicy(StubPolicyOutcome::Admit),),
        Err(ShadowStageError::RemeasurementDigestMismatch {
            declared: wrong_digest,
            remeasured: digest.clone(),
        })
    );

    // Missing W^X fails closed via policy port.
    assert_eq!(
        stage_shadow_payload(&sample_request(&digest, payload), &mut StubStagePolicy(StubPolicyOutcome::DenyWx),),
        Err(ShadowStageError::WxEnforcementRequired)
    );

    // Denied producer fails closed via policy port.
    assert_eq!(
        stage_shadow_payload(&sample_request(&digest, payload), &mut StubStagePolicy(StubPolicyOutcome::DenyProducer),),
        Err(ShadowStageError::ProducerAdmissionDenied)
    );

    // Tampered receipt fails verification.
    let mut tampered = receipt;
    tampered.extent_byte_len += 1;
    assert!(matches!(
        verify_shadow_stage_receipt(&tampered),
        Err(ShadowStageError::ReceiptDigestMismatch { .. })
    ));
    Ok(())
}
