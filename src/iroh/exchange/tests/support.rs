use super::*;

pub(super) fn import_test_link(
    root: &Path,
    chain: &crate::lineage::ChainScope,
    previous: Option<&crate::lineage::ChainLink>,
    payload_label: &str,
) -> crate::lineage::ChainLink {
    let value = test_link_value(root, chain, previous, payload_label);
    let link = crate::lineage::parse_chain_link(&value).expect("parse link");
    crate::journal::import_artifact(root, &value).expect("import raw link");
    link
}

pub(super) fn test_link_value(
    root: &Path,
    chain: &crate::lineage::ChainScope,
    previous: Option<&crate::lineage::ChainLink>,
    payload_label: &str,
) -> IoValue {
    let payload = stored_payload(root, payload_label);
    assert!(!payload_label.is_empty());
    assert!(!payload.artifact_ref.is_empty());
    let value = match previous {
        Some(previous) => crate::lineage::chain_link_value(&crate::lineage::ChainLinkInput::append(
            previous,
            payload,
            Vec::new(),
            sample_producer(),
            ref_for(&format!("append-input-{payload_label}")),
        )),
        None => crate::lineage::chain_link_value(&crate::lineage::ChainLinkInput::genesis(
            chain.clone(),
            payload,
            Vec::new(),
            sample_producer(),
            ref_for(&format!("genesis-input-{payload_label}")),
        )),
    };
    value.expect("test chain link value")
}

pub(super) fn stored_payload(root: &Path, label: &str) -> crate::lineage::ChainPayload {
    let artifact = record("test-payload", vec![string(label)]);
    let imported = crate::journal::import_artifact(root, &artifact).expect("import payload");
    crate::lineage::ChainPayload::new("test-payload", imported.artifact_ref, "molten.test.payload.v1")
}

pub(super) fn checkpoint_range_predicate(root: &Path, verify: &crate::lineage::ChainVerify) -> String {
    verify
        .predicate_receipt_refs
        .iter()
        .find(|predicate_ref| {
            let value = crate::journal::read_artifact(root, predicate_ref).expect("read predicate receipt");
            crate::lineage::parse_chain_predicate_receipt(&value).expect("parse predicate receipt").predicate
                == crate::lineage::CHECKPOINT_COVERS_RANGE_PREDICATE
        })
        .cloned()
        .expect("checkpoint range predicate ref")
}

pub(super) fn checkpoint_checks() -> Vec<crate::lineage::ChainCheck> {
    vec![
        crate::lineage::ChainCheck::pass("raft-control-plane-command"),
        crate::lineage::ChainCheck::pass("verified-range"),
        crate::lineage::ChainCheck::pass("checkpoint-freshness"),
    ]
}

pub(super) fn sample_producer() -> crate::lineage::ChainProducer {
    crate::lineage::ChainProducer::new("node:local", ref_for("producer-key"))
}

pub(super) fn ref_for(label: &str) -> String {
    canonical_hash(&record("test-ref", vec![string(label)])).expect("test ref")
}

pub(super) fn temp_dir(name: &str) -> crate::test_support::ProcessWorkspace {
    crate::test_support::process_workspace(name).expect("create isolated exchange workspace")
}
