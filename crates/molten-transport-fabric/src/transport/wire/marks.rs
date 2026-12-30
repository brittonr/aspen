pub(super) fn checks_value(checks: &[(&'static str, &'static str)]) -> preserves::IOValue {
    molten_preserves_shell::record("checks", vec![molten_preserves_shell::sequence(
        checks
            .iter()
            .map(|(name, status)| {
                molten_preserves_shell::record("check", vec![
                    molten_preserves_shell::string(name),
                    molten_preserves_shell::string(status),
                ])
            })
            .collect(),
    )])
}

pub(super) fn pass_fail(is_pass: bool) -> &'static str {
    if is_pass { "pass" } else { "fail" }
}

pub(super) fn optional_string_value(value: Option<&str>) -> preserves::IOValue {
    match value {
        Some(value) => molten_preserves_shell::record("some", vec![molten_preserves_shell::string(value)]),
        None => molten_preserves_shell::record("none", Vec::new()),
    }
}

pub(super) fn optional_u64_value(value: Option<u64>) -> preserves::IOValue {
    match value {
        Some(value) => molten_preserves_shell::record("some", vec![molten_preserves_shell::u64_value(value)]),
        None => molten_preserves_shell::record("none", Vec::new()),
    }
}
