//! The GC lifecycle of a destructive retention action: the dry-run plan and its gates, the apply
//! that recomputes the plan and runs the normal admission, the execution gate a subsystem consults
//! before mutating, the audit that links every step, and the lifecycle verdict over all four.
//!
//! Every step reads earlier artifacts through [`crate::port::Store`] and returns what the shell
//! persists; none of them writes.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub mod barrier;
pub mod chain;
pub mod commit;
pub mod draft;
pub mod launch;
pub mod trail;

/// The result of a kernel step that reads through the store `S`.
pub(crate) type StoreResult<T, S> =
    crate::failure::Result<T, crate::failure::PortError<<S as crate::port::Store>::Error>>;

/// The seven leading fields every GC lifecycle record shares, after its schema id was checked.
pub(crate) struct Heading {
    pub decision: String,
    pub subsystem: String,
    pub action: String,
    pub object_ref: String,
    pub object_kind: String,
    pub retention_class: String,
}

/// Which lifecycle record a [`Heading`] belongs to: `artifact` names it in denials
/// (`retention GC <artifact> schema`), `schema` is its schema id and `mode` its fixed mode.
pub(crate) struct HeadingSpec<'a> {
    pub artifact: &'a str,
    pub schema: &'a str,
    pub mode: &'a str,
}

/// Parses `<schema> <decision ..> <mode ..> <subsystem ..> <action ..> <object ..> <class ..>` at
/// the front of `fields`, in that order, and returns the remaining fields.
pub(crate) fn parse_heading<'a>(
    fields: &'a [molten_preserves_core::model::PackedValue],
    spec: &HeadingSpec<'_>,
) -> crate::failure::Result<(Heading, &'a [molten_preserves_core::model::PackedValue])> {
    let artifact = spec.artifact;
    let [schema, decision, mode, subsystem, action, object, class, rest @ ..] = fields else {
        return Err(crate::failure::KernelError::invalid_harness(format!("expected retention GC {artifact} record")));
    };
    crate::codec::reader::require_schema(
        schema,
        spec.schema,
        molten_preserves_core::view::FieldLabel(&format!("retention GC {artifact} schema")),
    )?;
    let decision = crate::codec::reader::record_string(decision, "decision")?;
    crate::vocab::validate_decision(&decision)?;
    if crate::codec::reader::record_string(mode, "mode")? != spec.mode {
        let mode = spec.mode;
        return Err(crate::failure::KernelError::invalid_harness(format!(
            "retention GC {artifact} mode must be {mode}"
        )));
    }
    let subsystem = crate::codec::reader::record_string(subsystem, "subsystem")?;
    crate::guard::validate_name(
        &subsystem,
        molten_preserves_core::view::FieldLabel(&format!("retention GC {artifact} subsystem")),
    )?;
    let action = crate::codec::reader::record_string(action, "action")?;
    crate::vocab::validate_action(&action)?;
    let (object_ref, object_kind) = crate::codec::reader::parse_object_value(object)?;
    let retention_class = crate::codec::reader::record_string(class, "class")?;
    crate::vocab::validate_class(&retention_class)?;
    let heading = Heading {
        decision,
        subsystem,
        action,
        object_ref,
        object_kind,
        retention_class,
    };
    debug_assert!(!heading.object_ref.is_empty());
    debug_assert!(!heading.subsystem.is_empty());
    Ok((heading, rest))
}
