pub(super) fn local_ref(kind: &str, label: &str) -> molten::failures::Result<String> {
    molten::codec::canonical_hash(&molten::codec::record("eval-cache-cli-ref", vec![
        molten::codec::string(kind),
        molten::codec::string(label),
    ]))
}

pub(super) fn preserves_sequence_strings(values: &[String]) -> preserves::IOValue {
    molten::codec::sequence(values.iter().map(molten::codec::string).collect())
}
