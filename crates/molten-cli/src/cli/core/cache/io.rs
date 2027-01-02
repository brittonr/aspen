pub(super) struct LocalRefInput<'a> {
    pub(super) kind: &'a str,
    pub(super) label: &'a str,
}

pub(super) fn local_ref(input: LocalRefInput<'_>) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("eval-cache-cli-ref", vec![
        molten::codec::string(input.kind),
        molten::codec::string(input.label),
    ]))
}

pub(super) fn preserves_sequence_strings(values: &[String]) -> preserves::IOValue {
    molten::codec::sequence(values.iter().map(molten::codec::string).collect())
}
