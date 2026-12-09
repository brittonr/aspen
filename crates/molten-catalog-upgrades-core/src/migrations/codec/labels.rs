//! Upgrade check sets and schema ids. Upgrade records admit only `pass` and `fail` statuses and
//! repeated names, and deny with the upgrade module's own texts, so they keep these readers rather
//! than the shared `view::parse_checks_record`.

use molten_preserves_core::model::*;

use super::*;
use crate::failure::*;
use crate::migrations::limits::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// `<checks [<check name "pass"> ...]>`.
pub(crate) fn passing_checks(names: &[&str]) -> PackedValue {
    let pairs: Vec<(&str, &str)> = names.iter().map(|name| (*name, "pass")).collect();
    molten_preserves_core::build::checks_value(&pairs)
}

/// The check names of `<checks [<check name status> ...]>`, each status `pass` or `fail`.
pub(crate) fn parse_checks(value: &PackedValue) -> Result<Vec<String>> {
    let checks = fields(value, "checks", 1)?;
    let items = required_sequence(&checks[0], "checks")?;
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let check = fields(item, "check", 2)?;
        let name = required_string(&check[0], "check name")?;
        let status = required_string(&check[1], "check status")?;
        if status != "pass" && status != "fail" {
            return Err(KernelError::invalid_harness(format!("upgrade check {name} has status {status}")));
        }
        push(&mut parsed, name, MAX_UPGRADE_TASKS, "upgrade checks")?;
    }
    Ok(parsed)
}

pub(crate) fn require_check(checks: &[String], expected: &str, context: &str) -> Result<()> {
    if checks.iter().any(|check| check == expected) {
        Ok(())
    } else {
        Err(KernelError::invalid_harness(format!("{context} missing {expected} check")))
    }
}

pub(crate) fn require_schema(value: &PackedValue, expected: &str, context: &str) -> Result<()> {
    let actual = required_string(value, context)?;
    if actual == expected {
        Ok(())
    } else {
        Err(KernelError::invalid_harness(format!("unsupported {context} schema {actual}; expected {expected}")))
    }
}
