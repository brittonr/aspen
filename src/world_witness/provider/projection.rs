pub(super) fn checkpoint_id(
    provider: &[u8; 32],
    namespace: &release_channel_index::model::Namespace,
    snapshot: &release_channel_index::model::Snapshot,
) -> Result<String, super::types::Error> {
    let pending = snapshot.pending.as_ref().map_or_else(
        || crate::codec::record("none", vec![]),
        |pending| {
            crate::codec::record("pending", vec![
                crate::codec::string(hex(&pending.reservation)),
                claim(Some(&pending.claim)),
                crate::codec::string(match pending.status {
                    release_channel_index::model::PendingStatus::Reserved => "reserved",
                    release_channel_index::model::PendingStatus::Orphan => "orphan",
                }),
            ])
        },
    );
    let projection = crate::codec::record("world-witness-index-checkpoint-v1", vec![
        crate::codec::string(hex(provider)),
        crate::codec::record("namespace", vec![
            crate::codec::string(&namespace.channel),
            crate::codec::string(&namespace.platform),
            crate::codec::string(&namespace.track),
        ]),
        crate::codec::string(snapshot.revision.to_string()),
        claim(snapshot.highest.as_ref()),
        claim(snapshot.committed.as_ref()),
        pending,
    ]);
    let bytes =
        crate::codec::canonical_bytes(&projection).map_err(|error| super::types::Error::invalid(error.to_string()))?;
    Ok(crate::codec::content_ref_from_bytes(&bytes))
}

fn claim(claim: Option<&release_channel_index::model::Claim>) -> preserves::IOValue {
    claim.map_or_else(
        || crate::codec::record("none", vec![]),
        |claim| {
            let predecessor = claim.predecessor.as_ref().map_or_else(
                || crate::codec::record("none", vec![]),
                |digest| crate::codec::record("some", vec![crate::codec::string(hex(digest))]),
            );
            crate::codec::record("claim", vec![
                crate::codec::string(claim.generation.to_string()),
                crate::codec::string(hex(&claim.digest)),
                predecessor,
            ])
        },
    )
}

pub(super) fn hex(bytes: &[u8; 32]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut value = String::with_capacity(64);
    for byte in bytes {
        value.push(DIGITS[usize::from(byte >> 4)] as char);
        value.push(DIGITS[usize::from(byte & 15)] as char);
    }
    value
}
