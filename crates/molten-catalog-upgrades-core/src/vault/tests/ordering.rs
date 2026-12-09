//! The redaction reason comes from the caller's marker port, which walks sets and dictionaries in
//! Preserves value order; the packed form keeps them in byte order, where `<private 2>` sorts
//! before `<credential 1>`.

use molten_preserves_core::build::*;

use super::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `#{<credential 1> <private 2>}`, whose first marker in value order is `credential`.
fn two_marker_set() -> PackedValue {
    PackedValue::Set(
        [
            record("credential", vec![u64_value(1)]),
            record("private", vec![u64_value(2)]),
        ]
        .into_iter()
        .collect(),
    )
}

fn reason_for(marker: Option<&str>) -> String {
    let reported = || Ok::<_, crate::failure::KernelError>(marker.map(str::to_string));
    let view = redacted_view(&two_marker_set(), None, reported).expect("redaction");
    view.marker.expect("marker").reason
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn the_reason_is_the_marker_the_port_reports() {
    let value = two_marker_set();
    let reported = || Ok::<_, crate::failure::KernelError>(Some("credential".to_string()));
    let view = redacted_view(&value, None, reported).expect("redaction");
    let (marker, transform) = (view.marker.expect("marker"), view.transform_receipt.expect("transform"));
    // The pre-extraction refs for this set under the default profile.
    assert_eq!(
        (marker.reason.as_str(), marker.marker_ref.as_str(), transform.receipt_ref.as_str()),
        (
            "credential",
            "blake3:c0bb218881ed30234aa62d031895a2eeadaf22257f3d93f7c089e099e299cde8",
            "blake3:a4bf7fe35e6a7a5d7dd58d6984a7445a57878ca6bf454c91a277669520a7a692",
        )
    );
    let byte_order = molten_preserves_core::inspect::catalog::find_sensitive(&value).expect("walk").expect("marker");
    assert_eq!((byte_order.token.as_str(), reason_for(Some("private")).as_str()), ("private", "private"));
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn markers_outside_the_named_reasons_fold_to_secret() {
    for marker in [Some("secret"), Some("confidential"), Some("secretive"), None] {
        assert_eq!(reason_for(marker), "secret", "{marker:?}");
    }
    for marker in ["credential", "private", "encrypted-ref"] {
        assert_eq!(reason_for(Some(marker)), marker);
    }
}

/// A port error type distinct from the kernel's, as a shell's is.
#[derive(Debug, PartialEq, Eq)]
enum ShellDenial {
    Kernel(crate::failure::KernelError),
    Unreadable,
}

impl From<crate::failure::KernelError> for ShellDenial {
    fn from(error: crate::failure::KernelError) -> Self {
        Self::Kernel(error)
    }
}

// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
#[test]
fn port_errors_return_unchanged_and_only_after_the_profile_is_admitted() {
    let value = two_marker_set();
    let unreadable = || Err::<Option<String>, _>(ShellDenial::Unreadable);
    assert_eq!(redacted_view(&value, None, unreadable), Err(ShellDenial::Unreadable));
    let denied = redacted_value(&value, Some("bad-profile"), unreadable).expect_err("bad profile");
    let profile_denial = redacted_value(&value, Some("bad-profile"), unconsulted).expect_err("bad profile");
    assert_eq!(denied, ShellDenial::Kernel(profile_denial));
}
