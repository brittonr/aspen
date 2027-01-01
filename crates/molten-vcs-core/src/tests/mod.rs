mod collab;
mod objects;
mod refs;
mod workspaces;

pub(super) fn digest(label: &str) -> crate::model::ContentDigest {
    crate::model::ContentDigest::of_bytes(label.as_bytes())
}

pub(super) fn valid_bundle() -> crate::state_machine::ProofCarryingMergeBundle {
    crate::state_machine::ProofCarryingMergeBundle {
        cairn_receipt_blake3: digest("cairn-receipt-1"),
        octet_receipt_blake3: digest("octet-receipt-1"),
        valence_receipt_blake3: Some(digest("valence-receipt-1")),
        ucan_grant_digest: digest("ucan-grant-1"),
        se_approval_digest: None,
    }
}
