//! Cairn's canonical JSON digest, which release promotion uses to recompute a strict
//! `cairn validate` receipt's `receipt_hash`.
//!
//! This mirrors `canonical_json` and `canonical_json_hash` in Cairn 0.2.1
//! (`crates/cairn-core/src/verified/evidence.rs`, lines 10-41 at
//! `965591480848b144bd7e4e7288d3c17675f2ea31`, the revision `flake.nix` pins as
//! `cairn-validator`): object keys are sorted recursively, the value is serialized with
//! `serde_json::to_string`, and the digest is the lowercase BLAKE3 hex of those bytes.
//!
//! It is mirrored rather than imported because `cairn-core` at that revision depends on
//! `artifact-auth-core` and `artifact-auth-ed25519` from a second `onix-artifact` revision
//! (`e41340be`, next to Molten's pinned `5f3962d7`). The release-dependency policy denies two
//! source identities for one package (`validate_resolved_package_identities`), and it is right
//! to. Neither build enables `serde_json/arbitrary_precision`, so numbers render identically;
//! `preserve_order` does not matter because the keys are sorted before serialization. The tests
//! pin digests that Cairn itself computed.

/// The lowercase BLAKE3 hex digest of `value` as Cairn canonical JSON.
pub fn canonical_json_hash(value: &serde_json::Value) -> String {
    blake3::hash(canonical_json(value).as_bytes()).to_hex().to_string()
}

/// `value` serialized with every object's keys in ascending byte order, as Cairn renders it.
fn canonical_json(value: &serde_json::Value) -> String {
    match serde_json::to_string(&sorted(value)) {
        Ok(text) => text,
        Err(error) => format!("serde_json_value_serialization_error:{error}"),
    }
}

#[octet::sealed_enum]
enum SortStep<'a> {
    Visit(&'a serde_json::Value),
    Array(usize),
    Entry(&'a str),
    Object(usize),
}

fn sorted(value: &serde_json::Value) -> serde_json::Value {
    let mut work = Vec::with_capacity(16);
    work.push(SortStep::Visit(value));
    let mut built = Vec::with_capacity(16);
    let mut entries: Vec<(&str, serde_json::Value)> = Vec::with_capacity(16);
    while let Some(step) = work.pop() {
        match step {
            SortStep::Visit(serde_json::Value::Object(object)) => {
                let ordered = object.iter().collect::<std::collections::BTreeMap<_, _>>();
                work.push(SortStep::Object(ordered.len()));
                for (key, child) in ordered.into_iter().rev() {
                    work.push(SortStep::Entry(key.as_str()));
                    work.push(SortStep::Visit(child));
                }
            }
            SortStep::Visit(serde_json::Value::Array(items)) => {
                work.push(SortStep::Array(items.len()));
                work.extend(items.iter().rev().map(SortStep::Visit));
            }
            SortStep::Visit(scalar) => built.push(scalar.clone()),
            SortStep::Array(count) => {
                let start = built.len().saturating_sub(count);
                let items = built.split_off(start);
                built.push(serde_json::Value::Array(items));
            }
            SortStep::Entry(key) => {
                let child = built.pop().unwrap_or(serde_json::Value::Null);
                entries.push((key, child));
            }
            SortStep::Object(count) => built.push(build_json_object(&mut entries, count)),
        }
    }
    debug_assert!(work.is_empty());
    debug_assert!(entries.is_empty());
    built.pop().unwrap_or_else(|| value.clone())
}

fn build_json_object(entries: &mut Vec<(&str, serde_json::Value)>, count: usize) -> serde_json::Value {
    let start = entries.len().saturating_sub(count);
    let map = entries.drain(start..).map(|(key, child)| (key.to_owned(), child)).collect();
    serde_json::Value::Object(map)
}

#[cfg(test)]
#[path = "digest/tests.rs"]
mod tests;
