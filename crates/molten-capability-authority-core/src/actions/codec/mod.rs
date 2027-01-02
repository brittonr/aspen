//! Canonical effect records: building and parsing manifests, handler profiles, requests,
//! responses, binding receipts, handler bindings, handles, compound profiles, dynamic operations,
//! cleanup receipts, handler-profile admission receipts, and profile replay bindings.

#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
mod composite;
mod handles;
mod intake;
mod read;
mod records;
mod replay;

pub use composite::*;
pub use handles::*;
pub use intake::*;
use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
pub use records::*;
pub use replay::*;

use super::*;
use crate::wire::*;

fn declared_effect_value(effect: &DeclaredEffect) -> PackedValue {
    record("declared-effect", vec![
        text_field(crate::wire::RecordTag("effect-id"), &effect.effect_id),
        text_field(crate::wire::RecordTag("operation"), &effect.operation),
        record("schemas", vec![string(&effect.input_schema_ref), string(&effect.output_schema_ref)]),
        text_field(crate::wire::RecordTag("resource-class"), &effect.resource_class),
        strings_field("capability", &effect.capability_refs),
        strings_field("evidence", &effect.evidence_refs),
    ])
}

fn scope_value(scope: &EffectScope) -> PackedValue {
    record("scope", vec![
        text_field(crate::wire::RecordTag("run"), &scope.run_ref),
        text_field(crate::wire::RecordTag("session"), &scope.session_ref),
        record("actor", vec![optional_ref_value(scope.actor_ref.as_deref())]),
        record("turn", vec![optional_ref_value(scope.turn_ref.as_deref())]),
    ])
}

fn parse_scope(value: &PackedValue) -> crate::denial::Result<EffectScope> {
    let scope = read::fields(value, "scope", 4)?;
    Ok(EffectScope {
        run_ref: read::record_ref(&scope[0], crate::wire::RecordTag("run"), "effect scope run ref")?,
        session_ref: read::record_ref(&scope[1], crate::wire::RecordTag("session"), "effect scope session ref")?,
        actor_ref: read::record_optional_ref(&scope[2], "actor")?,
        turn_ref: read::record_optional_ref(&scope[3], "turn")?,
    })
}
