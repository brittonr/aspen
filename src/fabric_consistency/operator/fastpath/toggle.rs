//! Enable and disable acceleration, with the consistency operator's preflight pattern.
//!
//! Enabling never applies: it resolves to `Denied`, or to `DryRun` only for an admitted, active
//! service under the experimental loopback harness selection (operator decision D1, compiled only
//! under `test-fixtures`). Live and production selections always deny. Disabling is the rollback
//! and is always permitted: it resolves to `DryRun` or applies a rollback to the disabled posture
//! through [`FastPathOperatorEffects`].

type Rollback = molten_fastpath_core::acceleration::ledger::RollbackEvidence;
type Posture = molten_fastpath_core::acceleration::blueprint::EnablementPosture;
type Selection = molten_fastpath_core::envelope::SelectionMode;
type Status = super::FastPathStatus;
type Action = super::super::Action;
type ExecutionStatus = super::super::ExecutionStatus;

/// Why an enable request is denied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AccelerationDenial {
    LiveSelection,
    ProductionSelection,
    /// A model or simulation selection, which never runs a live fast path.
    SelectionNotLiveHarness,
    NotAdmitted,
    ServiceInactive,
    /// The operator surface only dry-runs enablement.
    ApplyWithheld,
}

impl AccelerationDenial {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LiveSelection => "live-selection",
            Self::ProductionSelection => "production-selection",
            Self::SelectionNotLiveHarness => "selection-not-live-harness",
            Self::NotAdmitted => "not-admitted",
            Self::ServiceInactive => "service-inactive",
            Self::ApplyWithheld => "apply-withheld",
        }
    }
}

/// The descriptor fields a rollback needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccelerationPosture {
    pub enablement: Posture,
    pub rollback_posture_ref: String,
}

impl AccelerationPosture {
    pub fn of(descriptor: &molten_fastpath_core::acceleration::blueprint::ProfileDescriptor) -> Self {
        Self {
            enablement: descriptor.enablement,
            rollback_posture_ref: descriptor.rollback_posture_ref.clone(),
        }
    }
}

/// What a preflight acts on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AccelerationSubject {
    /// Enable against a verified status: its evidence ledger and production denial receipt.
    Enable {
        evidence_ref: String,
        production_admission_ref: String,
    },
    /// Disable through this rollback.
    Disable(Rollback),
}

impl AccelerationSubject {
    pub const fn action(&self) -> Action {
        match self {
            Self::Enable { .. } => Action::EnableAcceleration,
            Self::Disable(_) => Action::DisableAcceleration,
        }
    }
}

/// Whether an acceleration preflight previews or applies its action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum PreflightMode {
    DryRun,
    Apply,
}

impl PreflightMode {
    pub const fn is_dry_run(self) -> bool {
        matches!(self, Self::DryRun)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccelerationPreflight {
    pub dry_run: bool,
    pub denial: Option<AccelerationDenial>,
    pub subject: AccelerationSubject,
    pub preflight_ref: String,
}

/// The rollback effect: deactivate the fast path and record the rollback, returning its ref.
pub trait FastPathOperatorEffects {
    fn disable(&mut self, rollback: &Rollback) -> crate::failures::Result<String>;
}

/// The operator rolls back through the supervisor that owns the service, so a rolled-back service
/// stays original-only and is never restarted.
// r[impl molten.consensus.fast_path_acceleration.evidence]
impl<T, R, B, F> FastPathOperatorEffects for crate::fabric_consistency::fastpath::shell::FastPathOverseer<T, R, B, F>
where
    T: crate::fabric_consistency::fastpath::shell::FastPathTransport,
    R: crate::fabric_consistency::fastpath::shell::FastPathRouter,
    B: crate::fabric_consistency::fastpath::shell::ProposalBuffer,
    F: FnMut() -> crate::failures::Result<crate::fabric_consistency::fastpath::shell::FastPathBindings<T, R, B>>,
{
    fn disable(&mut self, rollback: &Rollback) -> crate::failures::Result<String> {
        Self::disable(self, rollback)
    }
}

/// Preflight enabling acceleration for the service `status` reads back.
// r[impl molten.consensus.fast_path_acceleration.nonclaims]
pub fn plan_enable_acceleration(
    status: &Status,
    mode: PreflightMode,
) -> crate::failures::Result<AccelerationPreflight> {
    super::verify_fast_path_status(status)?;
    let subject = AccelerationSubject::Enable {
        evidence_ref: status.evidence_ref.clone(),
        production_admission_ref: status.production_admission_ref.clone(),
    };
    preflight(mode.is_dry_run(), enable_denial(status, mode.is_dry_run()), subject)
}

/// Preflight the rollback from `posture` to the disabled posture; it is never denied.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub fn plan_disable_acceleration(
    posture: &AccelerationPosture,
    mode: PreflightMode,
    reason_ref: &str,
) -> crate::failures::Result<AccelerationPreflight> {
    if posture.rollback_posture_ref.trim().is_empty() || reason_ref.trim().is_empty() {
        return Err(crate::failures::Failure::invalid_harness(
            "fast-path rollback needs a posture ref and a reason ref",
        ));
    }
    let rollback = Rollback {
        rollback_posture_ref: posture.rollback_posture_ref.clone(),
        reason_ref: reason_ref.to_owned(),
        from: posture.enablement,
        to: Posture::Disabled,
    };
    preflight(mode.is_dry_run(), None, AccelerationSubject::Disable(rollback))
}

/// Execute a preflight. Enabling never reaches an effect; disabling applies the rollback unless
/// it is a dry run.
// r[impl molten.consensus.fast_path_acceleration.evidence]
pub fn execute_acceleration_action<E: FastPathOperatorEffects>(
    preflight: &AccelerationPreflight,
    effects: &mut E,
) -> crate::failures::Result<super::super::Execution> {
    if preflight.preflight_ref != preflight_ref(preflight.dry_run, preflight.denial, &preflight.subject)? {
        return Err(crate::failures::Failure::invalid_harness("fast-path operator preflight identity mismatch"));
    }
    let (status, effect_ref) = match (&preflight.subject, preflight.denial) {
        (_, Some(_)) => (ExecutionStatus::Denied, None),
        (
            AccelerationSubject::Enable {
                production_admission_ref,
                ..
            },
            None,
        ) => {
            super::verify_production_denial(false, production_admission_ref)?;
            (ExecutionStatus::DryRun, None)
        }
        (AccelerationSubject::Disable(_), None) if preflight.dry_run => (ExecutionStatus::DryRun, None),
        (AccelerationSubject::Disable(rollback), None) => {
            let effect_ref = effects.disable(rollback)?;
            crate::codec::validate_content_ref(&effect_ref)?;
            (ExecutionStatus::Applied, Some(effect_ref))
        }
    };
    let execution_ref =
        execution_ref(&preflight.preflight_ref, preflight.subject.action(), status, effect_ref.as_deref())?;
    debug_assert!(!preflight.preflight_ref.is_empty());
    debug_assert!(!execution_ref.is_empty());
    Ok(super::super::Execution {
        action: preflight.subject.action(),
        status,
        plan_ref: preflight.preflight_ref.clone(),
        effect_ref,
        execution_ref,
    })
}

fn enable_denial(status: &Status, dry_run: bool) -> Option<AccelerationDenial> {
    let is_admitted = status.admission == molten_fastpath_core::acceleration::ledger::AdmissionOutcome::Admitted;
    [
        (status.selection == Selection::Live, AccelerationDenial::LiveSelection),
        (status.selection == Selection::Production, AccelerationDenial::ProductionSelection),
        (
            !molten_fastpath_core::is_loopback_harness(status.selection),
            AccelerationDenial::SelectionNotLiveHarness,
        ),
        (!is_admitted, AccelerationDenial::NotAdmitted),
        (!status.is_active, AccelerationDenial::ServiceInactive),
        (!dry_run, AccelerationDenial::ApplyWithheld),
    ]
    .into_iter()
    .find_map(|(is_denied, denial)| is_denied.then_some(denial))
}

fn preflight(
    dry_run: bool,
    denial: Option<AccelerationDenial>,
    subject: AccelerationSubject,
) -> crate::failures::Result<AccelerationPreflight> {
    let preflight_ref = preflight_ref(dry_run, denial, &subject)?;
    Ok(AccelerationPreflight {
        dry_run,
        denial,
        subject,
        preflight_ref,
    })
}

fn optional(value: Option<preserves::IOValue>) -> preserves::IOValue {
    crate::codec::optional_value(value)
}

pub(super) fn preflight_ref(
    dry_run: bool,
    denial: Option<AccelerationDenial>,
    subject: &AccelerationSubject,
) -> crate::failures::Result<String> {
    let subject_value = match subject {
        AccelerationSubject::Enable {
            evidence_ref,
            production_admission_ref,
        } => crate::codec::record("enable", vec![
            crate::codec::string(evidence_ref),
            crate::codec::string(production_admission_ref),
        ]),
        AccelerationSubject::Disable(rollback) => crate::fabric_consistency::fastpath::shell::material_value(
            &molten_fastpath_core::acceleration::ledger::EvidencePayload::Rollback(rollback.clone())
                .canonical_material(),
        ),
    };
    debug_assert!(!subject.action().as_str().is_empty());
    debug_assert!(denial.is_none_or(|value| !value.as_str().is_empty()));
    crate::codec::canonical_hash(&crate::codec::record("fabric-consistency-fastpath-operator-preflight-v1", vec![
        crate::codec::string(subject.action().as_str()),
        crate::codec::bool_value(crate::codec::BooleanAtom::from(dry_run)),
        optional(denial.map(|denial| crate::codec::string(denial.as_str()))),
        subject_value,
    ]))
}

fn execution_ref(
    preflight_ref: &str,
    action: Action,
    status: ExecutionStatus,
    effect_ref: Option<&str>,
) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("fabric-consistency-fastpath-operator-execution-v1", vec![
        crate::codec::string(preflight_ref),
        crate::codec::string(action.as_str()),
        crate::codec::string(status.as_str()),
        optional(effect_ref.map(crate::codec::string)),
    ]))
}
