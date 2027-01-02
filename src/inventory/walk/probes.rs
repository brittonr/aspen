//! The catalog classification table: shell probes over root-only records (registry receipts,
//! transcripts, release snapshots, operator dogfood release evidence) interleaved with the
//! kernel's probes, in the fixed order whose first match wins.

use super::*;

type Labels = Result<Option<Vec<String>>>;

enum Probe {
    Shell(fn(&IoValue) -> Labels),
    Kernel(molten_catalog_upgrades_core::inventory::Probe),
}

const CLASSIFICATION_PROBES: &[Probe] = &[
    Probe::Shell(artifact_receipt_labels),
    Probe::Shell(transcript_receipt_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::replay_labels),
    Probe::Shell(artifact_release_snapshot_labels),
    Probe::Shell(release_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::retention_artifact_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::retention_plan_apply_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::retention_execute_audit_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::candidate_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::retention_tail_labels),
    Probe::Shell(transcript_artifact_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::upgrade_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::provenance_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::octet_evidence_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::octet_baseline_labels),
    Probe::Kernel(molten_catalog_upgrades_core::inventory::octet_gate_labels),
];

/// The labels of the first probe that recognizes `value`; none when a recognized record is
/// malformed.
pub(super) fn known_classifications(value: &IoValue) -> Vec<String> {
    let packed = super::packed(value).ok();
    known_classifications_result(value, packed.as_ref()).unwrap_or_default()
}

fn known_classifications_result(value: &IoValue, packed: Option<&Packed>) -> Result<Vec<String>> {
    for probe in CLASSIFICATION_PROBES {
        let labels = match (probe, packed) {
            (Probe::Shell(probe), _) => probe(value)?,
            (Probe::Kernel(probe), Some(packed)) => probe(packed)?,
            (Probe::Kernel(_), None) => None,
        };
        if let Some(labels) = labels {
            return Ok(labels);
        }
    }
    Ok(Vec::new())
}

fn artifact_receipt_labels(value: &IoValue) -> Labels {
    let Ok(receipt) = crate::objects::parse_artifact_receipt(value) else {
        return Ok(None);
    };
    Ok(Some(vec![
        "artifact-receipt:registry".to_string(),
        format!("receipt-operation:{}", receipt.operation),
        format!("receipt-decision:{}", receipt.decision),
    ]))
}

fn transcript_receipt_labels(value: &IoValue) -> Labels {
    let Ok(receipt) = crate::narratives::parse_transcript_run_receipt(value) else {
        return Ok(None);
    };
    Ok(Some(vec![
        "transcript:run-receipt".to_string(),
        format!("transcript-status:{}", receipt.decision),
        format!("transcript-mode:{}", receipt.mode),
    ]))
}

fn transcript_artifact_labels(value: &IoValue) -> Labels {
    if crate::narratives::parse_transcript_artifact(value).is_err() {
        return Ok(None);
    }
    Ok(Some(vec![
        "transcript:artifact".to_string(),
        "transcript-status:document".to_string(),
    ]))
}

fn push_prefixed(labels: &mut impl crate::bounded::VecSink<String>, prefix: &str, values: &[String]) -> Result<()> {
    for value in values {
        crate::bounded::push(labels, format!("{prefix}:{value}"), MAX_CATALOG_REFS, "catalog classifications")?;
    }
    Ok(())
}

fn artifact_release_snapshot_labels(value: &IoValue) -> Labels {
    let Ok(snapshot) = crate::objects::parse_release_snapshot_value(value) else {
        return Ok(None);
    };
    let mut labels = vec![
        "release-snapshot:artifact".to_string(),
        format!("release-snapshot-namespace:{}", snapshot.namespace_scope),
        format!("release-snapshot-id:{}", snapshot.snapshot_id),
        format!("release-snapshot-artifacts:{}", snapshot.artifact_refs.len()),
        format!("release-snapshot-signatures:{}", snapshot.signature_refs.len()),
    ];
    push_prefixed(&mut labels, "release-snapshot-caveat", &snapshot.caveats)?;
    push_prefixed(&mut labels, "release-snapshot-non-claim", &snapshot.non_claims)?;
    let profile = snapshot.redaction_profile_ref.as_slice();
    push_prefixed(&mut labels, "release-snapshot-redaction-profile", profile)?;
    push_prefixed(&mut labels, "release-snapshot-stale-evidence", &snapshot.stale_evidence_refs)?;
    Ok(Some(labels))
}

const RELEASE_BINDING: &str = "deterministic-replay:release-binding";

fn release_labels(value: &IoValue) -> Labels {
    if let Ok(receipt) = crate::pilot::parse_release_gate_receipt(value) {
        let mut labels = vec![
            RELEASE_BINDING.to_string(),
            format!("release-dogfood-decision:{}", receipt.decision),
        ];
        labels.extend(receipt.replay_index_refs.iter().map(|reference| format!("release-replay-index:{reference}")));
        return Ok(Some(labels));
    }
    if let Ok(evidence) = crate::pilot::parse_nix_dogfood_evidence(value) {
        let refs = [
            &evidence.replay_verify_ref,
            &evidence.replay_index_ref,
            &evidence.release_gate_ref,
        ];
        return Ok(Some(gate_bound_labels(refs)));
    }
    if let Ok(receipt) = crate::pilot::parse_nix_dogfood_verify_receipt(value) {
        return Ok(Some(decided_labels(DecidedLabels {
            decision: &receipt.decision,
            verify: &receipt.replay_verify_ref,
            index: &receipt.replay_index_ref,
        })));
    }
    if let Ok(bundle) = crate::pilot::parse_release_evidence_bundle(value) {
        let refs = [
            &bundle.replay_verify_ref,
            &bundle.replay_index_ref,
            &bundle.release_gate_ref,
        ];
        return Ok(Some(gate_bound_labels(refs)));
    }
    let Ok(receipt) = crate::pilot::parse_release_evidence_bundle_verify_receipt(value) else {
        return Ok(None);
    };
    debug_assert!(!receipt.decision.is_empty());
    debug_assert!(!receipt.replay_verify_ref.is_empty());
    Ok(Some(decided_labels(DecidedLabels {
        decision: &receipt.decision,
        verify: &receipt.replay_verify_ref,
        index: &receipt.replay_index_ref,
    })))
}

fn gate_bound_labels([verify, index, gate]: [&String; 3]) -> Vec<String> {
    vec![
        RELEASE_BINDING.to_string(),
        format!("release-dogfood-replay-verify:{verify}"),
        format!("release-dogfood-replay-index:{index}"),
        format!("release-dogfood-release-gate:{gate}"),
    ]
}

struct DecidedLabels<'a> {
    decision: &'a str,
    verify: &'a str,
    index: &'a str,
}

fn decided_labels(labels: DecidedLabels<'_>) -> Vec<String> {
    vec![
        RELEASE_BINDING.to_string(),
        format!("release-dogfood-decision:{}", labels.decision),
        format!("release-dogfood-replay-verify:{}", labels.verify),
        format!("release-dogfood-replay-index:{}", labels.index),
    ]
}
