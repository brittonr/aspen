use super::*;

struct InterruptedPromotion {
    promoted: Promoted,
    reservation_ref: String,
    attempt_ref: molten_core::world_promotion::WorldReleaseAttemptRef,
    next_attempt_ref: String,
}

impl InterruptedPromotion {
    fn new() -> TestResult<Self> {
        let promoted = Promoted::new()?;
        let storage = promoted.root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
        let (reservation_ref, attempt_ref) = interrupt_attempt(&storage)?;
        let reconciled = run_reconcile(promoted.temporary.path())?;
        assert!(reconciled.contains("unresolved_count=1\n"), "stdout={reconciled}");
        assert!(reconciled.contains("automatic_retry=false\n"), "stdout={reconciled}");
        let outbox = run_success(&["outbox-inspect", "--state-root", promoted.path()?])?;
        assert!(outbox.contains(&format!("reservation.uncertain={reservation_ref}\n")), "stdout={outbox}");
        assert!(outbox.contains("dispatch_authorized=false\n"), "stdout={outbox}");
        Ok(Self {
            promoted,
            reservation_ref,
            attempt_ref,
            next_attempt_ref: reference("operator-next-attempt"),
        })
    }

    fn retry(&self, authority: Option<&std::path::Path>, is_acknowledged: bool) -> TestResult<std::process::Output> {
        let mut arguments: Vec<&str> = vec![
            "retry-plan",
            "--state-root",
            self.promoted.path()?,
            "--request",
            path_str(&self.promoted.request_path)?,
            "--reservation-ref",
            self.reservation_ref.as_str(),
            "--attempt-ref",
            self.attempt_ref.as_str(),
            "--next-attempt-ref",
            self.next_attempt_ref.as_str(),
        ];
        if let Some(authority) = authority {
            arguments.extend([
                "--authority",
                path_str(authority)?,
                "--trusted-signer",
                self.promoted.signer_hex.as_str(),
            ]);
        }
        if is_acknowledged {
            arguments.push("--acknowledge-duplicate-risk");
        }
        debug_assert!(!self.reservation_ref.is_empty());
        debug_assert!(arguments.len() >= 11);
        command::run_output(&arguments)
    }

    fn abandon(&self, authority: Option<&std::path::Path>, is_acknowledged: bool) -> TestResult<std::process::Output> {
        let mut arguments: Vec<&str> = vec![
            "abandon",
            "--state-root",
            self.promoted.path()?,
            "--request",
            path_str(&self.promoted.request_path)?,
            "--attempt-ref",
            self.attempt_ref.as_str(),
        ];
        if let Some(authority) = authority {
            arguments.extend([
                "--authority",
                path_str(authority)?,
                "--trusted-signer",
                self.promoted.signer_hex.as_str(),
            ]);
        }
        if is_acknowledged {
            arguments.push("--acknowledge-unknown-outcome");
        }
        debug_assert!(!self.attempt_ref.as_str().is_empty());
        debug_assert!(arguments.len() >= 7);
        command::run_output(&arguments)
    }

    /// A grant for `action` on this reservation and attempt whose file name and single-use nonce
    /// derive from `label`.
    fn grant(&self, spec: GrantSpec<'_>) -> TestResult<std::path::PathBuf> {
        self.promoted.operator_grant(&format!("{}.json", spec.label), &signed::OperatorGrant {
            action: spec.action,
            reservation_ref: self.reservation_ref.as_str(),
            attempt_ref: Some(self.attempt_ref.as_str()),
            generation: spec.generation,
            admitted: spec.is_admitted,
            nonce_label: spec.label,
        })
    }
}

struct GrantSpec<'a> {
    label: &'a str,
    action: &'a str,
    generation: u64,
    is_admitted: bool,
}

struct GrantTargets<'a> {
    primary: &'a str,
    other: &'a str,
}

struct OperatorGrants {
    current: std::path::PathBuf,
    stale: std::path::PathBuf,
    revoked: std::path::PathBuf,
    expired: std::path::PathBuf,
    other_action: std::path::PathBuf,
}

impl OperatorGrants {
    fn new(interrupted: &InterruptedPromotion, targets: GrantTargets<'_>) -> TestResult<Self> {
        let grant = |purpose: &str, action: &str, generation: u64, is_admitted: bool| {
            let label = format!("{purpose}-for-{action}");
            interrupted.grant(GrantSpec {
                label: &label,
                action,
                generation,
                is_admitted,
            })
        };
        let expired = grant("expired", targets.primary, 2, true)?;
        signed::edit_authority(&expired, |authority| authority.expires_at = 1)?;
        let wrong_label = format!("wrong-action-for-{}", targets.primary);
        let current = grant("current", targets.primary, 2, true)?;
        debug_assert!(current.is_file());
        debug_assert!(expired.is_file());
        Ok(Self {
            current,
            stale: grant("stale", targets.primary, 1, true)?,
            revoked: grant("revoked", targets.primary, 2, false)?,
            expired,
            // Labelled by the action it is presented to, so its nonce is distinct from every
            // grant issued for `other_action` itself.
            other_action: interrupted.grant(GrantSpec {
                label: &wrong_label,
                action: targets.other,
                generation: 2,
                is_admitted: true,
            })?,
        })
    }
}

fn attempt_state(interrupted: &InterruptedPromotion) -> TestResult<molten_core::world_promotion::RolloutReleaseState> {
    let attempt = interrupted
        .promoted
        .store()?
        .read_attempt(&interrupted.attempt_ref)
        .map_err(|err| fail("read", err))?
        .ok_or_else(|| "missing attempt".to_string())?;
    Ok(attempt.state)
}

fn assert_retry_planning(interrupted: &InterruptedPromotion) -> TestResult {
    let grants = OperatorGrants::new(interrupted, GrantTargets {
        primary: "plan-retry",
        other: "abandon-uncertain",
    })?;
    for (authority, is_acknowledged) in [
        (None, true),
        (Some(grants.stale.as_path()), true),
        (Some(grants.revoked.as_path()), true),
        (Some(grants.expired.as_path()), true),
        (Some(grants.other_action.as_path()), true),
        (Some(grants.current.as_path()), false),
    ] {
        assert!(!interrupted.retry(authority, is_acknowledged)?.status.success());
    }
    let planned = interrupted.retry(Some(grants.current.as_path()), true)?;
    assert!(planned.status.success(), "stderr={}", String::from_utf8_lossy(&planned.stderr));
    let planned = String::from_utf8(planned.stdout).map_err(|err| fail("utf-8 stdout", err))?;
    assert!(planned.contains("same_logical_release=true\n"), "stdout={planned}");
    assert!(planned.contains("duplicate_risk_acknowledged=true\n"), "stdout={planned}");
    assert!(planned.contains("external_completion_proven=false\n"), "stdout={planned}");
    // The single-use grant was consumed by the plan it authorized.
    let replayed = interrupted.retry(Some(grants.current.as_path()), true)?;
    assert!(!replayed.status.success());
    assert!(String::from_utf8_lossy(&replayed.stderr).contains("AuthorityNonceConsumed"));
    assert_eq!(attempt_state(interrupted)?, molten_core::world_promotion::RolloutReleaseState::Uncertain);
    Ok(())
}

fn assert_abandon(interrupted: &InterruptedPromotion) -> TestResult {
    let grants = OperatorGrants::new(interrupted, GrantTargets {
        primary: "abandon-uncertain",
        other: "plan-retry",
    })?;
    for (authority, is_acknowledged) in [
        (grants.stale.as_path(), true),
        (grants.revoked.as_path(), true),
        (grants.expired.as_path(), true),
        (grants.other_action.as_path(), true),
        (grants.current.as_path(), false),
    ] {
        assert!(!interrupted.abandon(Some(authority), is_acknowledged)?.status.success());
    }
    assert!(!interrupted.abandon(None, true)?.status.success());
    assert_eq!(attempt_state(interrupted)?, molten_core::world_promotion::RolloutReleaseState::Uncertain);
    let abandoned = interrupted.abandon(Some(grants.current.as_path()), true)?;
    assert!(abandoned.status.success(), "stderr={}", String::from_utf8_lossy(&abandoned.stderr));
    let abandoned = String::from_utf8(abandoned.stdout).map_err(|err| fail("utf-8 stdout", err))?;
    assert!(abandoned.contains("attempt_state=abandoned\n"), "stdout={abandoned}");
    assert!(abandoned.contains("reservation_state=abandoned\n"), "stdout={abandoned}");
    assert!(abandoned.contains("external_completion_proven=false\n"), "stdout={abandoned}");
    let store = interrupted.promoted.store()?;
    let attempt_record = store
        .read_attempt(&interrupted.attempt_ref)
        .map_err(|err| fail("read", err))?
        .ok_or_else(|| "missing attempt".to_string())?;
    assert_eq!(attempt_record.state, molten_core::world_promotion::RolloutReleaseState::Abandoned);
    assert_eq!(attempt_record.outcome, molten_core::world_promotion::RolloutAttemptOutcome::Unknown);
    // The reservation left `uncertain` with its attempt, so reconcile reports nothing unresolved.
    let reservations = store.list_reservations().map_err(|err| fail("reservations", err))?;
    assert_eq!(reservations[0].state, molten_core::world_promotion::RolloutReleaseState::Abandoned);
    drop(store);
    let reconciled = run_reconcile(interrupted.promoted.temporary.path())?;
    assert!(reconciled.contains("unresolved_count=0\n"), "stdout={reconciled}");
    Ok(())
}

// r[verify molten.world_promotion.reconciliation]
// r[verify molten.world_promotion.dispatch]
// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
// r[verify molten.world_commit.promotion_atomic_dispatch_and_readback]
#[test]
fn retry_planning_and_abandon_after_lost_completion_require_current_operator_authority() -> TestResult {
    let interrupted = InterruptedPromotion::new()?;
    assert_retry_planning(&interrupted)?;
    assert_abandon(&interrupted)
}

// r[verify molten.world_promotion.reconciliation]
// r[verify molten.world_commit.promotion_authority_action_and_canonical_binding]
#[test]
fn deny_command_requires_current_operator_authority() -> TestResult {
    let promoted = Promoted::new()?;
    let reservation_ref = promoted.store()?.list_reservations().map_err(|err| fail("reservations", err))?[0]
        .reservation_ref
        .to_string();
    let deny = |authority: &std::path::Path| -> TestResult<std::process::Output> {
        command::run_output(&[
            "deny",
            "--state-root",
            promoted.path()?,
            "--request",
            path_str(&promoted.request_path)?,
            "--reservation-ref",
            reservation_ref.as_str(),
            "--authority",
            path_str(authority)?,
            "--trusted-signer",
            promoted.signer_hex.as_str(),
        ])
    };
    let grant = |name: &str, action: &str, generation: u64, admitted: bool| {
        promoted.operator_grant(name, &signed::OperatorGrant {
            action,
            reservation_ref: reservation_ref.as_str(),
            attempt_ref: (action != "deny-reservation").then_some(reservation_ref.as_str()),
            generation,
            admitted,
            nonce_label: name,
        })
    };
    let refused = [
        grant("deny-stale.json", "deny-reservation", 1, true)?,
        grant("deny-revoked.json", "deny-reservation", 2, false)?,
        grant("deny-as-retry.json", "plan-retry", 2, true)?,
        promoted.authority_path.clone(),
    ];
    for authority in &refused {
        assert!(!deny(authority)?.status.success());
        let reservations = promoted.store()?.list_reservations().map_err(|err| fail("reservations", err))?;
        assert_eq!(reservations[0].state, molten_core::world_promotion::RolloutReleaseState::Committed);
    }
    let current = grant("deny-current.json", "deny-reservation", 2, true)?;
    let denied = deny(&current)?;
    assert!(denied.status.success(), "stderr={}", String::from_utf8_lossy(&denied.stderr));
    assert!(String::from_utf8_lossy(&denied.stdout).contains("decision=denied\n"));
    let reservations = promoted.store()?.list_reservations().map_err(|err| fail("reservations", err))?;
    assert_eq!(reservations[0].state, molten_core::world_promotion::RolloutReleaseState::Denied);
    let replayed = deny(&current)?;
    assert!(!replayed.status.success());
    assert!(String::from_utf8_lossy(&replayed.stderr).contains("AuthorityNonceConsumed"));
    Ok(())
}
