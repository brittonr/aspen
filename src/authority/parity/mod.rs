//! Canonical byte parity for every capability-authority record builder.
//!
//! Each case builds one record through the public facade from fixed inputs. The expected
//! identities were recorded from the pre-extraction root implementation, so any change to the
//! canonical packed bytes of a receipt, token, claim, or effect record fails here.

mod authority;
mod capability;
mod effects;

type IoValue = preserves::IOValue;

/// The canonical `blake3:` reference of `label`'s bytes.
fn r(label: &str) -> String {
    crate::preserves_rail::content_ref_from_bytes(label.as_bytes())
}

fn rs(labels: &[&str]) -> Vec<String> {
    labels.iter().map(|label| r(label)).collect()
}

fn check(cases: Vec<(&'static str, IoValue)>, expected: &[(&str, &str)]) {
    let actual = cases
        .iter()
        .map(|(name, value)| (*name, crate::preserves_rail::canonical_hash(value).expect("canonical hash")))
        .collect::<Vec<_>>();
    let rendered = actual.iter().map(|(name, hash)| format!("(\"{name}\", \"{hash}\"),")).collect::<Vec<_>>();
    let expected = expected.iter().map(|(name, hash)| (*name, (*hash).to_string())).collect::<Vec<_>>();
    assert_eq!(actual, expected, "parity table:\n{}", rendered.join("\n"));
}
