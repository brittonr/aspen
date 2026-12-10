pub(super) fn checks_value(checks: &[(&'static str, &'static str)]) -> preserves::IOValue {
    crate::codec::record("checks", vec![crate::codec::sequence(
        checks
            .iter()
            .map(|(name, status)| {
                crate::codec::record("check", vec![crate::codec::string(name), crate::codec::string(status)])
            })
            .collect(),
    )])
}

pub(super) fn pass_fail(is_pass: bool) -> &'static str {
    if is_pass { "pass" } else { "fail" }
}

pub(super) fn optional_string_value(value: Option<&str>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::string(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}

pub(super) fn optional_u64_value(value: Option<u64>) -> preserves::IOValue {
    match value {
        Some(value) => crate::codec::record("some", vec![crate::codec::u64_value(value)]),
        None => crate::codec::record("none", Vec::new()),
    }
}
