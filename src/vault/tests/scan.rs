//! The structural redaction rule against the rules it replaced: the yes/no decision against the
//! rendered text form, and the marker reason against the first structural sensitive marker in
//! Preserves value order, the order the pre-extraction `IOValue` walk visited sets and
//! dictionaries.

use molten_preserves_core::model::*;

use super::*;

type TestCase = hegel::TestCase;

/// The text rule the structural scan replaced: the text form contains `<label`.
fn text_marker(value: &IoValue) -> bool {
    let rendered = crate::codec::to_text(value).expect("text");
    molten_catalog_upgrades_core::vault::SENSITIVE_RECORD_LABELS
        .iter()
        .any(|label| rendered.contains(&format!("<{label}")))
}

/// A node's children in preorder: a record's label before its fields, a dictionary key before its
/// value, and set items and dictionary entries sorted by Preserves value order.
fn value_order_children(value: &IoValue) -> Vec<IoValue> {
    if value.is_record() {
        let fields = value.iter().map(IoValue::from);
        let children: Vec<IoValue> = std::iter::once(IoValue::from(value.label())).chain(fields).collect();
        debug_assert!(!children.is_empty());
        return children;
    }
    if value.is_sequence() {
        return value.iter().map(IoValue::from).collect();
    }
    if value.is_set() {
        let mut items = value.iter().map(IoValue::from).collect::<Vec<_>>();
        items.sort();
        return items;
    }
    if value.is_dictionary() {
        let mut entries =
            value.entries().map(|(key, item)| (IoValue::from(key), IoValue::from(item))).collect::<Vec<_>>();
        entries.sort_by(|left, right| left.0.cmp(&right.0));
        let entry_count = entries.len();
        let children: Vec<IoValue> = entries.into_iter().flat_map(|(key, item)| [key, item]).collect();
        debug_assert_eq!(children.len(), entry_count.saturating_mul(2));
        return children;
    }
    value.as_embedded().map(|inner| inner.into_owned()).into_iter().collect()
}

/// The first symbol, record labels included, that names a structural sensitive marker, in
/// preorder.
fn value_order_marker(value: &IoValue) -> Option<String> {
    let mut pending = vec![value.clone()];
    while let Some(next) = pending.pop() {
        let markers = molten_preserves_core::inspect::catalog::SENSITIVE_STRUCTURAL_MARKERS;
        if let Some(name) = next.as_symbol().filter(|name| markers.contains(&name.as_ref())) {
            return Some(name.into_owned());
        }
        pending.extend(value_order_children(&next).into_iter().rev());
    }
    None
}

/// The reason the pre-extraction redaction derived from that marker.
fn base_reason(marker: Option<String>) -> String {
    match marker.as_deref() {
        Some(reason @ ("credential" | "private" | "encrypted-ref")) => reason.to_string(),
        Some(_) | None => "secret".to_string(),
    }
}

const FRAGMENTS: [&str; 20] = [
    "",
    "<",
    "secret",
    "credential",
    "conf",
    "idential",
    " ",
    "x",
    "-ref",
    "encrypted",
    "private",
    "'",
    "\\",
    "\"",
    "é",
    "1",
    "|",
    "a|b",
    ".~",
    "{",
];

/// A whole sensitive label half the time, so containers often hold several markers; otherwise
/// up to three fragments, including bare-symbol punctuation and quoting characters.
fn token(tc: &TestCase) -> String {
    if tc.draw(hegel::generators::booleans()) {
        let labels = molten_catalog_upgrades_core::vault::SENSITIVE_RECORD_LABELS;
        return tc.draw(hegel::generators::sampled_from(labels)).to_string();
    }
    (0..3).map(|_| tc.draw(hegel::generators::sampled_from(FRAGMENTS.as_slice()))).collect()
}

/// Up to four values from the top of `stack`, in the order they were pushed.
fn take(tc: &TestCase, stack: &mut Vec<PackedValue>) -> Vec<PackedValue> {
    let arity = usize::from(tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(4)));
    stack.split_off(stack.len() - arity.min(stack.len()))
}

/// A record whose label is the first of `items`, which may itself be a record, and whose fields
/// are the rest.
fn labelled_by_a_value(items: Vec<PackedValue>) -> PackedValue {
    let mut items = items.into_iter();
    let label = items.next().unwrap_or_else(|| PackedValue::string("label"));
    PackedValue::record(label, items.collect())
}

/// Consecutive `items` as dictionary keys and values.
fn dictionary(items: Vec<PackedValue>) -> PackedValue {
    let mut items = items.into_iter();
    let filler = || molten_preserves_core::build::u64_value(1);
    let entries = std::iter::from_fn(|| items.next().map(|key| (key, items.next().unwrap_or_else(filler))));
    PackedValue::Dictionary(entries.collect())
}

/// One step of the build: a token leaf, or a container around values from the top of `stack`.
fn step(tc: &TestCase, stack: &mut Vec<PackedValue>) -> PackedValue {
    match tc.draw(hegel::generators::integers::<u8>().min_value(0).max_value(9)) {
        0 => PackedValue::symbol(&token(tc)),
        1 => PackedValue::string(&token(tc)),
        2 => PackedValue::ByteString(token(tc).into_bytes()),
        3 => molten_preserves_core::build::u64_value(1),
        4 => PackedValue::record(PackedValue::symbol(&token(tc)), take(tc, stack)),
        5 => labelled_by_a_value(take(tc, stack)),
        6 => PackedValue::Sequence(take(tc, stack)),
        7 => PackedValue::Set(take(tc, stack).into_iter().collect()),
        8 => dictionary(take(tc, stack)),
        _ => PackedValue::embedded(stack.pop().unwrap_or_else(|| PackedValue::symbol(&token(tc)))),
    }
}

/// Tokens as symbols, strings and byte strings, inside records (symbol labels, any value as a
/// label, later fields), sequences, sets, dictionary keys and values, and embedded values. The
/// value is built bottom-up on a stack; values left over at the end form one sequence.
fn drawn_value(tc: &TestCase) -> PackedValue {
    let steps = tc.draw(hegel::generators::integers::<u8>().min_value(1).max_value(16));
    let mut stack = Vec::with_capacity(usize::from(steps));
    for _ in 0..steps {
        let built = step(tc, &mut stack);
        stack.push(built);
    }
    match stack.len() {
        1 => stack.remove(0),
        _ => PackedValue::Sequence(stack),
    }
}

#[hegel::test(test_cases = 256)]
fn structural_redaction_agrees_with_the_text_form_and_value_order(tc: TestCase) {
    let value = shell(&drawn_value(&tc));
    let is_marked = text_marker(&value);
    let view = redacted_view(&value, None).expect("redaction");
    let expected_reason = is_marked.then(|| base_reason(value_order_marker(&value)));
    assert_eq!(
        (contains_secret_marker(&value).expect("scan"), view.marker.map(|marker| marker.reason)),
        (is_marked, expected_reason),
        "{value:?}"
    );
}
