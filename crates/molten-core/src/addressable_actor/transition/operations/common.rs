use crate::addressable_actor::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

pub(super) fn wake_effect(reason: &WakeReason, wake_ref: &str) -> super::super::EffectDraft {
    let kind = match reason {
        WakeReason::Message { .. } => EntityEffectIntentKind::DeliverMessage,
        WakeReason::Timer { .. } => EntityEffectIntentKind::InvokeTimer,
        WakeReason::Connection { .. } => EntityEffectIntentKind::AcceptConnection,
        WakeReason::Operator { .. } => EntityEffectIntentKind::NotifyOperator,
    };
    draft(kind, Some(wake_ref.to_string()), Some(reason.subject_ref().to_string()))
}

pub(super) fn change(
    kind: EntityTransitionKind,
    next: EntityLedger,
    effects: Vec<super::super::EffectDraft>,
) -> super::super::PlannedChange {
    super::super::PlannedChange {
        kind,
        next,
        effects,
        restored_classes: Vec::new(),
    }
}

pub(super) fn draft(
    kind: EntityEffectIntentKind,
    wake_ref: Option<String>,
    subject_ref: Option<String>,
) -> super::super::EffectDraft {
    super::super::EffectDraft {
        kind,
        wake_ref,
        subject_ref,
    }
}

pub(super) fn illegal(phase: EntityPhase, operation: &str) -> EntityError {
    EntityError::IllegalPhase {
        phase,
        operation: operation.to_string(),
    }
}
