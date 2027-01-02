// r[verify molten.resources.no_std_retention_and_resources_kernels]

use crate::failure::*;
use crate::port::*;
use crate::review::disclosure::*;
use crate::vocab::*;

#[test]
fn destructive_actions_are_exactly_delete_tombstone_redact_and_compact() {
    for action in [ACTION_DELETE, ACTION_TOMBSTONE, ACTION_REDACT, ACTION_COMPACT] {
        assert!(is_destructive_action(action), "{action} must be destructive");
    }
    for action in [
        ACTION_PIN,
        ACTION_UNPIN,
        ACTION_RETAIN,
        ACTION_ELIGIBILITY,
        "Delete",
        "",
    ] {
        assert!(!is_destructive_action(action), "{action} must not be destructive");
    }
}

#[test]
fn validators_accept_members() {
    for class in CLASSES {
        assert_eq!(validate_class(class), Ok(()));
    }
    for action in ACTIONS {
        assert_eq!(validate_action(action), Ok(()));
    }
    assert_eq!(validate_pin_source(SOURCE_OPERATOR_HOLD), Ok(()));
    assert_eq!(validate_admission_kind(ADMISSION_KIND_REMOTE_GC), Ok(()));
    assert_eq!(validate_decision("deny"), Ok(()));
    assert_eq!(validate_audit_step_status("not-required", molten_preserves_core::view::FieldLabel("step")), Ok(()));
}

#[test]
fn validators_name_rejected_values_with_shell_messages() {
    let rejected = [
        (validate_class("forever"), "unsupported retention class forever"),
        (validate_pin_source("hunch"), "unsupported retention pin source hunch"),
        (validate_action("shred"), "unsupported retention action shred"),
        (validate_admission_kind("vibe"), "unsupported retention admission kind vibe"),
        (validate_decision("maybe"), "unsupported retention admission decision maybe"),
        (
            validate_audit_step_status("unknown", molten_preserves_core::view::FieldLabel("plan step")),
            "unsupported plan step: unknown",
        ),
    ];
    for (result, message) in rejected {
        assert_eq!(result, Err(KernelError::invalid_harness(message)));
    }
}

#[test]
fn port_failures_render_the_failing_side() {
    let kernel: PortError<&str> = PortError::from(KernelError::invalid_harness("expected <retention-pin-v1 ...>"));
    assert_eq!(kernel.to_string(), "invalid harness artifact: expected <retention-pin-v1 ...>");
    let adapter: PortError<&str> = PortError::Store("io error: missing file");
    assert_eq!(adapter.to_string(), "io error: missing file");
}

#[test]
fn export_profiles_round_trip_and_reject_unknown_names() {
    for disclosure in [
        CandidateBundleExportProfile::Internal,
        CandidateBundleExportProfile::Public,
        CandidateBundleExportProfile::Diagnostic,
    ] {
        assert_eq!(CandidateBundleExportProfile::parse(disclosure.as_str()), Ok(disclosure));
    }
    assert_eq!(CandidateBundleExportProfile::Public.loss_classification(), "deny-sensitive");
    let error = CandidateBundleExportProfile::parse("Public").expect_err("profile names are case-sensitive");
    assert!(error.to_string().starts_with("unsupported retention bundle export profile Public;"));
}

#[test]
fn directories_are_distinct_relative_names() {
    let mut names = Directory::ALL.map(Directory::as_str).to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), Directory::ALL.len());
    assert!(names.iter().all(|name| !name.is_empty() && !name.contains('/') && !name.starts_with('.')));
    assert_eq!(Directory::GcExecutes.as_str(), "gc-executes");
}

/// Big-endian bytes: `head`, `zeros` zero bytes, then `tail`.
fn wide(head: &[u8], zeros: usize, tail: &[u8]) -> molten_preserves_core::model::signed::PackedInteger {
    let bytes = [head, &vec![0; zeros], tail].concat();
    molten_preserves_core::model::signed::PackedInteger::from_be_bytes(&bytes).expect("minimal integer")
}

#[test]
fn decimal_renders_integers_wider_than_128_bits() {
    let cases = [
        (wide(&[0x01], 16, &[]), "340282366920938463463374607431768211456"),
        (wide(&[0xff], 16, &[]), "-340282366920938463463374607431768211456"),
        (wide(&[0x01], 18, &[0x30, 0x39]), "1461501637330902918203684832716283019655932555321"),
        (
            wide(&[0xff], 21, &[0x3a, 0xde, 0x68, 0xb1]),
            "-1606938044258990275541962092341162602522202993782791847647055",
        ),
    ];
    for (number, expected) in cases {
        assert_eq!(crate::codec::numbers::decimal(&number), expected);
    }
}

#[test]
fn decimal_negation_carries_only_through_zero_bytes() {
    let cases = [
        ([[0xfe].as_slice(), &[0xff; 16]].concat(), "-340282366920938463463374607431768211457"),
        ([[0xfe].as_slice(), &[0xff; 15], &[0x00]].concat(), "-340282366920938463463374607431768211712"),
        ([[0x00, 0xff].as_slice(), &[0x00; 15]].concat(), "338953138925153547590470800371487866880"),
    ];
    for (bytes, expected) in cases {
        let number =
            molten_preserves_core::model::signed::PackedInteger::from_be_bytes(&bytes).expect("minimal integer");
        assert_eq!(crate::codec::numbers::decimal(&number), expected);
    }
}
