//! `<upgrade-task-v1 id <kind k> <subject s> <from r?> <to r?> <preconditions [...]>
//! <postconditions [...]> <reversible b>>`.

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;

use crate::failure::*;
use crate::migrations::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

// r[impl molten.catalog.no_std_catalog_upgrades_and_policy_kernel]
pub fn upgrade_task_value(task: &UpgradeTaskInput) -> Result<PackedValue> {
    super::validate_task_input(task)?;
    Ok(record("upgrade-task-v1", vec![
        string(&task.task_id),
        record("kind", vec![string(&task.kind)]),
        record("subject", vec![string(&task.subject)]),
        record("from", vec![optional_ref_value(task.from_ref.as_deref())]),
        record("to", vec![optional_ref_value(task.to_ref.as_deref())]),
        record("preconditions", vec![refs_sequence(&task.precondition_refs)]),
        record("postconditions", vec![refs_sequence(&task.postcondition_refs)]),
        record("reversible", vec![bool_value(BooleanAtom::from(task.reversible))]),
    ]))
}

/// The tasks of `<tasks [...]>`, in plan order.
pub(crate) fn parse_tasks(value: &PackedValue) -> Result<Vec<UpgradeTask>> {
    let fields = codec::simple_record_fields(value, "tasks", 1)?;
    let items = codec::required_sequence(&fields[0], "upgrade tasks")?;
    items.iter().map(parse_task).collect()
}

fn parse_task(value: &PackedValue) -> Result<UpgradeTask> {
    let fields = codec::top_record(value, "upgrade-task-v1", 8)?;
    let reversible = codec::simple_record_fields(&fields[7], "reversible", 1)?;
    Ok(UpgradeTask {
        task_id: codec::required_string(&fields[0], "upgrade task id")?,
        kind: codec::record_string(&fields[1], "kind")?,
        subject: codec::record_string(&fields[2], "subject")?,
        from_ref: codec::record_optional_ref(&fields[3], "from")?,
        to_ref: codec::record_optional_ref(&fields[4], "to")?,
        precondition_refs: codec::record_ref_sequence(&fields[5], "preconditions")?,
        postcondition_refs: codec::record_ref_sequence(&fields[6], "postconditions")?,
        reversible: codec::required_bool(&reversible[0], "reversible")?,
    })
}
