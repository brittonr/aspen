use molten_core::world_replay::*;

use super::super::*;
use super::model::*;
use super::support::*;

struct IngestReview {
    verifications: Vec<PlaybackImportVerification>,
    diagnostics: Vec<String>,
}

// r[impl molten.world_replay.import]
pub fn ingest_playback_capsule(
    request: &PlaybackBlueprintRequest,
    payloads: &[PlaybackMemberPayload],
    ports: PlaybackImportPorts<'_>,
) -> molten_node_host::error::Result<PlaybackImportOutcome> {
    plan_playback(request).map_err(core_issues)?;
    let payloads = payload_map(payloads)?;
    let review = verify_ingest_members(request, &payloads, ports.validation)?;
    if !review.diagnostics.is_empty() {
        return denied_ingest_outcome(request, review, ports.receipts);
    }
    publish_ingest_outcome(request, &payloads, review.verifications, ports.publication, ports.receipts)
}

fn verify_ingest_members(
    request: &PlaybackBlueprintRequest,
    payloads: &std::collections::BTreeMap<&str, &PlaybackMemberPayload>,
    validation: &mut dyn WorldReplayImportValidationPort,
) -> molten_node_host::error::Result<IngestReview> {
    let mut diagnostics = Vec::with_capacity(request.bounds.max_diagnostics);
    let mut verifications = Vec::with_capacity(request.capsule.members.len());
    for member in &request.capsule.members {
        let Some(payload) = payloads.get(member.object_ref.as_str()) else {
            diagnostics.push(format!("missing-member:{}", member.object_ref));
            continue;
        };
        if u64::try_from(payload.bytes.len()).ok() != Some(member.length_bytes) {
            diagnostics.push(format!("member-length-mismatch:{}", member.object_ref));
            continue;
        }
        let verification = validation.verify_member(member, payload)?;
        diagnostics.extend(inspect_verification(member, &verification)?);
        verifications.push(verification);
    }
    diagnostics.extend(extra_payload_diagnostics(request, payloads));
    diagnostics.sort();
    diagnostics.dedup();
    if diagnostics.len() > request.bounds.max_diagnostics {
        let retained = request.bounds.max_diagnostics.saturating_sub(1);
        diagnostics.truncate(retained);
        diagnostics.push("diagnostic-bound-exhausted".to_string());
    }
    debug_assert!(diagnostics.len() <= request.bounds.max_diagnostics);
    debug_assert!(verifications.len() <= request.capsule.members.len());
    Ok(IngestReview {
        verifications,
        diagnostics,
    })
}

fn inspect_verification(
    member: &PlaybackPodMember,
    verification: &PlaybackImportVerification,
) -> molten_node_host::error::Result<Vec<String>> {
    let mut diagnostics = Vec::with_capacity(MAX_WORLD_REPLAY_DIAGNOSTICS);
    molten_preserves_shell::require_content_ref_field(
        &verification.observation_ref,
        molten_preserves_shell::FieldLabel("world replay import verification"),
    )?;
    let is_member_match =
        verification.object_ref == member.object_ref && verification.length_bytes == member.length_bytes;
    let is_verified = verification.canonical && verification.identity_verified;
    if !is_member_match || !is_verified {
        diagnostics.push(format!("member-verification-failed:{}", member.object_ref));
    }
    if verification.sensitive_plaintext_found {
        diagnostics.push(format!("plaintext-sensitive-member:{}", member.object_ref));
    }
    if verification.bearer_material_found {
        diagnostics.push(format!("bearer-material-member:{}", member.object_ref));
    }
    if matches!(member.protection, PlaybackMemberProtection::Ciphertext { .. }) && !verification.decryption_available {
        diagnostics.push(format!("decryption-unavailable:{}", member.object_ref));
    }
    debug_assert!(!verification.observation_ref.is_empty());
    debug_assert!(diagnostics.len() <= MAX_WORLD_REPLAY_DIAGNOSTICS);
    Ok(diagnostics)
}

fn extra_payload_diagnostics(
    request: &PlaybackBlueprintRequest,
    payloads: &std::collections::BTreeMap<&str, &PlaybackMemberPayload>,
) -> Vec<String> {
    let mut diagnostics = Vec::with_capacity(request.bounds.max_diagnostics);
    for payload_ref in payloads.keys() {
        if !request.capsule.members.iter().any(|member| member.object_ref == **payload_ref) {
            diagnostics.push(format!("undeclared-member:{payload_ref}"));
        }
    }
    diagnostics
}

fn denied_ingest_outcome(
    request: &PlaybackBlueprintRequest,
    review: IngestReview,
    receipts: &mut dyn WorldReplayReceiptPort,
) -> molten_node_host::error::Result<PlaybackImportOutcome> {
    let receipt_input = ingest_receipt_input(
        request,
        PlaybackImportDecision::Denied,
        review.verifications.len(),
        None,
        review.diagnostics,
    );
    let (receipt, receipt_record) = canonicalize_playback_import_attestation(receipt_input)?;
    publish_exact(receipts, &receipt_record)?;
    Ok(PlaybackImportOutcome {
        verifications: review.verifications,
        staged_refs: Vec::new(),
        receipt,
        receipt_record,
    })
}

fn publish_ingest_outcome(
    request: &PlaybackBlueprintRequest,
    payloads: &std::collections::BTreeMap<&str, &PlaybackMemberPayload>,
    verifications: Vec<PlaybackImportVerification>,
    publication: &mut dyn WorldReplayImportPublicationPort,
    receipts: &mut dyn WorldReplayReceiptPort,
) -> molten_node_host::error::Result<PlaybackImportOutcome> {
    let verification_by_ref = verifications
        .iter()
        .map(|verification| (verification.object_ref.as_str(), verification))
        .collect::<std::collections::BTreeMap<_, _>>();
    let staged_refs = stage_verified_members(request, payloads, &verification_by_ref, publication)?;
    let availability_ref = publication.publish_available(&request.capsule.capsule_ref, &staged_refs)?;
    molten_preserves_shell::require_content_ref_field(
        &availability_ref,
        molten_preserves_shell::FieldLabel("world replay capsule availability"),
    )?;
    let receipt_input = ingest_receipt_input(
        request,
        PlaybackImportDecision::Available,
        verifications.len(),
        Some(availability_ref),
        Vec::new(),
    );
    let (receipt, receipt_record) = canonicalize_playback_import_attestation(receipt_input)?;
    publish_exact(receipts, &receipt_record)?;
    debug_assert_eq!(staged_refs.len(), request.capsule.members.len());
    debug_assert_eq!(receipt.decision, PlaybackImportDecision::Available);
    Ok(PlaybackImportOutcome {
        verifications,
        staged_refs,
        receipt,
        receipt_record,
    })
}

fn stage_verified_members(
    request: &PlaybackBlueprintRequest,
    payloads: &std::collections::BTreeMap<&str, &PlaybackMemberPayload>,
    verifications: &std::collections::BTreeMap<&str, &PlaybackImportVerification>,
    publication: &mut dyn WorldReplayImportPublicationPort,
) -> molten_node_host::error::Result<Vec<String>> {
    let mut staged_refs = Vec::with_capacity(request.capsule.members.len());
    for member in &request.capsule.members {
        let payload = payloads
            .get(member.object_ref.as_str())
            .ok_or_else(|| molten_node_host::error::Failure::invalid_harness("verified replay payload disappeared"))?;
        let verification = verifications.get(member.object_ref.as_str()).ok_or_else(|| {
            molten_node_host::error::Failure::invalid_harness("replay member verification disappeared")
        })?;
        let staged_ref = publication.stage_member(member, payload, verification)?;
        molten_preserves_shell::require_content_ref_field(
            &staged_ref,
            molten_preserves_shell::FieldLabel("world replay staged member"),
        )?;
        staged_refs.push(staged_ref);
    }
    Ok(staged_refs)
}

fn ingest_receipt_input(
    request: &PlaybackBlueprintRequest,
    decision: PlaybackImportDecision,
    verified_members: usize,
    availability_ref: Option<String>,
    diagnostics: Vec<String>,
) -> PlaybackImportReceipt {
    PlaybackImportReceipt {
        schema: WORLD_REPLAY_IMPORT_RECEIPT_SCHEMA.to_string(),
        receipt_ref: placeholder_ref(),
        decision,
        capsule_ref: request.capsule.capsule_ref.clone(),
        verified_members,
        availability_ref,
        diagnostics,
        branch_moved: false,
        runtime_activated: false,
        authority_granted: false,
        non_claims: playback_non_claims(),
    }
}
