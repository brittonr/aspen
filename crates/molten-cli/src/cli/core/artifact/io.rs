pub(super) fn local_ref(kind: &str, label: &str) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("artifact-cli-ref", vec![
        molten::codec::string(kind),
        molten::codec::string(label),
    ]))
}
