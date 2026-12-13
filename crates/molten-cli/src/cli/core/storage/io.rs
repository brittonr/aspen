pub(super) fn local_ref(kind: &str, namespace: &str, key: &str) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("typed-storage-cli-ref", vec![
        molten::codec::string(kind),
        molten::codec::string(namespace),
        molten::codec::string(key),
    ]))
}
