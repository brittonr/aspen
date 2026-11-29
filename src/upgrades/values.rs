//! The `IOValue` facade over the kernel's packed values, the strict Octet source-gate port, and
//! name-move planning.

use molten_catalog_upgrades_core::upgrades::SourceGatePort;

use super::*;

type Failure = crate::error::Failure;
type PackedValue = molten_preserves_core::model::PackedValue;
type Path = std::path::Path;
type Result<T, E = Failure> = std::result::Result<T, E>;
type SourceGateVerdict = molten_catalog_upgrades_core::upgrades::SourceGateVerdict;

pub(super) fn io(value: &PackedValue) -> Result<IoValue> {
    crate::preserves_rail::iovalue_from_packed(value)
}

pub(super) fn packed(value: &IoValue) -> Result<PackedValue> {
    crate::preserves_rail::packed_from_iovalue(value)
}

pub fn upgrade_task_value(task: &UpgradeTaskInput) -> Result<IoValue> {
    io(&molten_catalog_upgrades_core::upgrades::upgrade_task_value(task)?)
}

pub fn upgrade_plan_value(input: &UpgradePlanInput) -> Result<IoValue> {
    io(&molten_catalog_upgrades_core::upgrades::upgrade_plan_value(input, &mut OctetSourceGates)?)
}

pub fn parse_upgrade_plan(value: &IoValue) -> Result<UpgradePlan> {
    let plan = molten_catalog_upgrades_core::upgrades::parse_upgrade_plan(&packed(value)?)?;
    Ok(plan.with_value(value.clone()))
}

pub fn parse_upgrade_receipt(value: &IoValue) -> Result<UpgradeReceipt> {
    let receipt = molten_catalog_upgrades_core::upgrades::parse_upgrade_receipt(&packed(value)?)?;
    Ok(receipt.with_value(value.clone()))
}

pub(super) fn parse_name_pointer(value: &IoValue) -> Result<NamePointer> {
    let pointer = molten_catalog_upgrades_core::upgrades::parse_name_pointer(&packed(value)?)?;
    Ok(pointer.with_value(value.clone()))
}

/// A kernel-issued receipt, parsed, with the `IOValue` the store writes.
pub(super) fn issued_receipt(value: &PackedValue) -> Result<UpgradeReceipt> {
    let receipt = molten_catalog_upgrades_core::upgrades::parse_upgrade_receipt(value)?;
    Ok(receipt.with_value(io(value)?))
}

/// Validates strict Octet source-gate receipts for the `upgrade-plan` consumer against the Octet
/// configuration this executable was built from.
struct OctetSourceGates;

impl SourceGatePort<IoValue> for OctetSourceGates {
    type Error = Failure;

    fn validate_source_gate(&mut self, subject_ref: &str, receipt: &IoValue) -> Result<SourceGateVerdict> {
        let validation =
            crate::octet_gate::validate_octet_source_gate(&crate::octet_gate::OctetSourceGateValidationInput {
                consumer: "upgrade-plan".to_string(),
                subject_ref: subject_ref.to_string(),
                receipt_value: Some(receipt.clone()),
                source_scope: Vec::new(),
            })?;
        Ok(SourceGateVerdict {
            is_pass: validation.decision == "pass",
            validation_ref: validation.validation_ref,
        })
    }
}

pub fn name_move_plan_value(ledger_root: &Path, input: &NameMovePlanInput) -> Result<IoValue> {
    name_move_plan_value_with_registry(None, ledger_root, input)
}

/// Plans a name move whose impact set comes from the artifact registry's reverse dependencies
/// when `registry_root` is given, else from the ledger.
pub fn name_move_plan_value_with_registry(
    registry_root: Option<&Path>,
    ledger_root: &Path,
    input: &NameMovePlanInput,
) -> Result<IoValue> {
    molten_catalog_upgrades_core::upgrades::validate_name_move(input)?;
    let seeds = std::slice::from_ref(&input.from_ref);
    let impact_refs = match registry_root {
        Some(registry_root) => crate::artifacts::impact_refs(registry_root, seeds)?,
        None => super::walks::compute_impact_set(ledger_root, seeds)?,
    };
    upgrade_plan_value(&molten_catalog_upgrades_core::upgrades::name_move_plan_input(input, impact_refs))
}
