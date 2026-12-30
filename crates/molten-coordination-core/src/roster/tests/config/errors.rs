//! Denial texts and classes: each renders the message the shell's `Failure` carried before the
//! extraction, and every registry denial is an invalid-harness denial.

use molten_preserves_core::fault::Classified;

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

fn message(result: Result<impl core::fmt::Debug, crate::roster::RegistryError>) -> String {
    let error = result.expect_err("denied");
    assert_eq!(error.failure_kind(), molten_preserves_core::fault::FailureKind::InvalidHarness);
    error.to_string()
}

// r[verify molten.coordination.no_std_coordination_and_registry_kernel]
#[test]
fn field_readers_render_the_pre_extraction_denials() {
    assert_eq!(
        message(crate::roster::columns::record_string(&molten_preserves_core::build::string("bare"), "group")),
        "expected <group ...>"
    );
    assert_eq!(
        message(crate::roster::columns::record_string(
            &molten_preserves_core::build::record("group", vec![molten_preserves_core::build::u64_value(1)]),
            "group"
        )),
        "expected string for group"
    );
    assert_eq!(
        message(crate::roster::columns::record_u64(
            &molten_preserves_core::build::record("term", vec![molten_preserves_core::build::string("one")]),
            "term"
        )),
        "expected u64 for term"
    );
    let too_large = molten_preserves_core::model::PackedValue::from(u128::from(u64::MAX) + 1);
    assert_eq!(
        message(crate::roster::columns::record_u64(
            &molten_preserves_core::build::record("term", vec![too_large]),
            "term"
        )),
        "u64 out of range for term: The value 18446744073709551616 is out of range"
    );
    assert_eq!(
        message(crate::roster::columns::record_bool(
            &molten_preserves_core::build::record("duplicate", vec![molten_preserves_core::build::string("no")]),
            "duplicate"
        )),
        "expected bool for duplicate"
    );
    assert_eq!(
        crate::roster::columns::record_u64(
            &molten_preserves_core::build::record("term", vec![molten_preserves_core::build::u64_value(7)]),
            "term"
        ),
        Ok(7)
    );
}

#[test]
fn optional_refs_accept_none_some_and_a_bare_ref() {
    let reference = super::support::test_ref("optional");
    assert_eq!(
        crate::roster::columns::parse_optional_ref_value(&molten_preserves_core::build::record("none", Vec::new())),
        Ok(None)
    );
    assert_eq!(
        crate::roster::columns::parse_optional_ref_value(&molten_preserves_core::build::record("some", vec![
            molten_preserves_core::build::string(&reference)
        ])),
        Ok(Some(reference.clone()))
    );
    assert_eq!(
        crate::roster::columns::parse_optional_ref_value(&molten_preserves_core::build::string(&reference)),
        Ok(Some(reference))
    );
    assert_eq!(
        message(crate::roster::columns::parse_optional_ref_value(&molten_preserves_core::build::string("blake3:00"))),
        "expected canonical content ref for optional raft ref, got blake3:00: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:00"
    );
}

#[test]
fn command_denials_name_the_shape_schema_and_admission() {
    assert_eq!(
        message(crate::roster::parse_control_registry_command(&molten_preserves_core::build::record(
            "actor-message-v1",
            Vec::new()
        ))),
        "expected <control-registry-command-v1 ...>"
    );
    let wrong_schema = molten_preserves_core::build::record("control-registry-command-v1", vec![
        molten_preserves_core::build::string("molten.other.v1"),
        molten_preserves_core::build::record("operation", vec![molten_preserves_core::build::string("remove")]),
        molten_preserves_core::build::record("namespace", vec![molten_preserves_core::build::string("policy")]),
        molten_preserves_core::build::record("name", vec![molten_preserves_core::build::string("runtime")]),
        molten_preserves_core::build::record("target", vec![molten_preserves_core::build::record("none", Vec::new())]),
        molten_preserves_core::build::record("checks", vec![molten_preserves_core::model::PackedValue::Sequence(
            Vec::new(),
        )]),
    ]);
    assert_eq!(
        message(crate::roster::parse_control_registry_command(&wrong_schema)),
        "expected control registry command schema molten.control-registry.command.v1, got molten.other.v1"
    );
    let set_without_target =
        crate::roster::control_registry_command_value(&crate::roster::ControlRegistryCommandInput {
            operation: "set-policy-version".to_owned(),
            namespace: "policy".to_owned(),
            name: "runtime".to_owned(),
            target_ref: None,
        });
    assert_eq!(message(set_without_target), "operation set-policy-version is not admitted for namespace policy");
}
