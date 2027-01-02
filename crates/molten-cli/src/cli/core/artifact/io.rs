pub(super) struct LocalRefInput<'a> {
    pub(super) kind: &'a str,
    pub(super) label: &'a str,
}

pub(super) fn local_ref(input: LocalRefInput<'_>) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("artifact-cli-ref", vec![
        molten::codec::string(input.kind),
        molten::codec::string(input.label),
    ]))
}
