//! Short-id resolution against the parity capture, candidate matching, and full-ref denials.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;

use crate::inventory::tests::fixtures::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn resolve(prefix: &str, min_length: usize, candidates: Vec<String>) -> ShortIdResolution {
    let input = ShortIdInput {
        prefix: prefix.to_string(),
        min_length,
        visibility: full_visibility(),
    };
    crate::inventory::resolve_short_id(&input, candidates).expect("resolution")
}

fn refs(resolution: &ShortIdResolution) -> (String, String, String) {
    (
        resolution.decision.clone(),
        canonical_hash(&resolution.value),
        canonical_hash(&resolution.receipt_value),
    )
}

#[test]
fn empty_registry_denials_match_capture() {
    let full = test_ref("full");
    let cases = [
        (
            "0123abcd",
            8,
            "fcb604ca64298a0abee675e632ea90404a12fc24a2980a2c46fcd2c04eadbac3",
            "5c820a0d6c9eb267a48cdd55dc80d574b6c8e1f5ede91d87d117aada4491fef9",
        ),
        (
            "0123",
            8,
            "8bb8efd1a6682c362766295e5ca7e5f2b75ad1b3da5a5808f59201306c3ab51d",
            "7577110932cdd956ee2c93cefa5abd2b8c35bcb41fe709a736e3a6daa63c17df",
        ),
        (
            "ABCDEF",
            0,
            "fce45c8d779c932d52a341f4b280abaa634be1038ee326a160c33b72f7712f36",
            "c19c14a1d33547a9dc051f8b6aa5b075b4b4d7529092d478a9ef4ba59307a600",
        ),
        (
            "blake3:",
            0,
            "9cfb6aa791468d2dc045eb374cc1de42cbd1df39b9b1a6b0400ac45fb9695c04",
            "061d0ee660c52cf394567ec549f349bc246fa9415414349b2a45c7e9fe0086a6",
        ),
        (
            "blake3:zz",
            0,
            "a00d74929b566142982e541b49a1689c7cce6870f2bc37faa06f8be73c7b9dfb",
            "c8293987bd52a19d418a9fd61c77a7b38703ccac5b0095408edc50b5626f59a5",
        ),
        (
            full.as_str(),
            8,
            "b0e73f941bd9866d51d725c3d1a90830ea42d5e29141573e0ce359c6b7c3da8b",
            "bab5241ac2af4132f50443f28c9305e4a22f58a817d32c78d6d51028c42bc8ec",
        ),
    ];
    for (prefix, min_length, value, receipt) in cases {
        let expected = ("deny".to_string(), blake(value), blake(receipt));
        assert_eq!(refs(&resolve(prefix, min_length, Vec::new())), expected, "prefix {prefix}");
    }
}

#[test]
fn empty_prefix_is_denied() {
    let input = ShortIdInput {
        prefix: String::new(),
        min_length: 8,
        visibility: VisibilityInput::default(),
    };
    let error = crate::inventory::resolve_short_id(&input, Vec::new()).expect_err("empty prefix");
    assert_eq!(error.failure_text(), "invalid harness artifact: catalog short id prefix must not be empty");
}

#[test]
fn unique_prefix_expands_and_shared_prefix_is_ambiguous() {
    let first = test_ref("first");
    let second = test_ref("second");
    let unique = resolve(&first[7..19], 8, vec![first.clone(), second.clone()]);
    assert_eq!((unique.decision.as_str(), unique.full_ref.as_deref()), ("pass", Some(first.as_str())));
    let every = resolve(&first[7..8], 0, vec![first.clone(), first.clone()]);
    assert_eq!((every.decision.as_str(), every.candidates.len()), ("deny", 2));
    let too_short = resolve(&first[7..10], 8, vec![first.clone()]);
    assert_eq!((too_short.decision.as_str(), too_short.candidates.len()), ("deny", 0));
    let full = resolve(&second, 8, vec![first, second.clone()]);
    assert_eq!(full.full_ref, Some(second));
}

#[test]
fn full_references_pass_and_hidden_or_malformed_ones_deny() {
    let visibility = full_visibility();
    let visible = test_ref("visible");
    assert_eq!(crate::inventory::full_reference(&visible, &visibility), Ok(Some(visible.clone())));
    assert_eq!(crate::inventory::full_reference("abcdef0123", &visibility), Ok(None));
    let hidden = crate::inventory::full_reference(&test_ref("hidden"), &visibility).expect_err("hidden");
    assert_eq!(
        hidden.failure_text(),
        "invalid harness artifact: catalog ref blake3:bf47de64316cc4d01940d60e3377e7e64fe1958e32ac6e8a70add5d78199256e \
         is hidden"
    );
    let malformed = crate::inventory::full_reference("blake3:zz", &visibility).expect_err("malformed");
    assert_eq!(
        malformed.failure_text(),
        "invalid harness artifact: malformed full content ref: invalid harness artifact: content ref must be \
         blake3:<64 lowercase hex chars>, got blake3:zz"
    );
}
