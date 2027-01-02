pub(super) struct LocalRefInput<'a> {
    pub(super) kind: &'a str,
    pub(super) namespace: &'a str,
    pub(super) key: &'a str,
}

pub(super) fn local_ref(input: LocalRefInput<'_>) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("typed-storage-cli-ref", vec![
        molten::codec::string(input.kind),
        molten::codec::string(input.namespace),
        molten::codec::string(input.key),
    ]))
}
