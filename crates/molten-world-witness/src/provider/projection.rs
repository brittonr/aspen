pub(super) fn checkpoint_id(
    provider: &[u8; 32],
    namespace: &release_channel_index::model::Namespace,
    snapshot: &release_channel_index::model::Snapshot,
) -> Result<String, super::types::Error> {
    let pending = snapshot.pending.as_ref().map_or_else(
        || molten_preserves_shell::record("none", vec![]),
        |pending| {
            molten_preserves_shell::record("pending", vec![
                molten_preserves_shell::string(hex(&pending.reservation)),
                claim(Some(&pending.claim)),
                molten_preserves_shell::string(match pending.status {
                    release_channel_index::model::PendingStatus::Reserved => "reserved",
                    release_channel_index::model::PendingStatus::Orphan => "orphan",
                }),
            ])
        },
    );
    let projection = molten_preserves_shell::record("world-witness-index-checkpoint-v1", vec![
        molten_preserves_shell::string(hex(provider)),
        molten_preserves_shell::record("namespace", vec![
            molten_preserves_shell::string(&namespace.channel),
            molten_preserves_shell::string(&namespace.platform),
            molten_preserves_shell::string(&namespace.track),
        ]),
        molten_preserves_shell::string(snapshot.revision.to_string()),
        claim(snapshot.highest.as_ref()),
        claim(snapshot.committed.as_ref()),
        pending,
    ]);
    let bytes = molten_preserves_shell::canonical_bytes(&projection)
        .map_err(|error| super::types::Error::invalid(error.to_string()))?;
    let id = molten_preserves_shell::content_ref_from_bytes(&bytes);
    debug_assert!(!bytes.is_empty());
    debug_assert!(id.starts_with("blake3:"));
    Ok(id)
}

fn claim(claim: Option<&release_channel_index::model::Claim>) -> preserves::IOValue {
    claim.map_or_else(
        || molten_preserves_shell::record("none", vec![]),
        |claim| {
            let predecessor = claim.predecessor.as_ref().map_or_else(
                || molten_preserves_shell::record("none", vec![]),
                |digest| molten_preserves_shell::record("some", vec![molten_preserves_shell::string(hex(digest))]),
            );
            molten_preserves_shell::record("claim", vec![
                molten_preserves_shell::string(claim.generation.to_string()),
                molten_preserves_shell::string(hex(&claim.digest)),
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
