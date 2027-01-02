use super::*;

pub(super) fn run_reconcile(root: &std::path::Path) -> TestResult<String> {
    run_success(&["reconcile", "--state-root", path_str(root)?])
}

/// A previous process claimed the only reservation and stored an attempt, then
/// stopped before recording the dispatcher result (a lost completion).
pub(super) fn interrupt_attempt(
    storage: &molten_node_host::node_state::Scope,
) -> TestResult<(String, molten_core::world_promotion::WorldReleaseAttemptRef)> {
    let attempt_ref = molten_core::world_promotion::WorldReleaseAttemptRef::new(reference("interrupted-attempt"))
        .map_err(|err| fail("attempt ref", err))?;
    let mut store = LocalRolloutLedger::open(storage).map_err(|err| fail("promotion store", err))?;
    let reservations = store.list_reservations().map_err(|err| fail("reservations", err))?;
    let reservation_ref =
        reservations.first().ok_or_else(|| "missing reservation".to_string())?.reservation_ref.clone();
    let mut reservation = store
        .claim_reservation(&reservation_ref)
        .map_err(|err| fail("claim", err))?
        .ok_or_else(|| "missing claimed reservation".to_string())?;
    reservation.state = molten_core::world_promotion::RolloutReleaseState::Attempting;
    store.update_reservation(&reservation).map_err(|err| fail("attempting reservation", err))?;
    store
        .store_attempt(&molten_core::world_promotion::RolloutAttemptRecord {
            reservation_ref: reservation_ref.clone(),
            attempt_ref: attempt_ref.clone(),
            state: molten_core::world_promotion::RolloutReleaseState::Attempting,
            observation_ref: None,
            outcome: molten_core::world_promotion::RolloutAttemptOutcome::Unknown,
            external_completion_proven: false,
        })
        .map_err(|err| fail("attempting attempt", err))?;
    debug_assert_eq!(reservation.state, molten_core::world_promotion::RolloutReleaseState::Attempting);
    debug_assert!(!reservation_ref.as_str().is_empty());
    Ok((reservation_ref.to_string(), attempt_ref))
}

pub(super) struct Promoted {
    pub(super) temporary: tempfile::TempDir,
    pub(super) root: DirectoryRoot,
    pub(super) request_path: std::path::PathBuf,
    pub(super) authority_path: std::path::PathBuf,
    pub(super) closure_path: std::path::PathBuf,
    pub(super) signer_hex: String,
}

impl Promoted {
    pub(super) fn new() -> TestResult<Self> {
        let temporary = tempfile::tempdir().map_err(|err| fail("temporary root", err))?;
        let root = DirectoryRoot::open(temporary.path()).map_err(|err| fail("state root", err))?;
        root.create_layout().map_err(|err| fail("layout", err))?;
        let policy_ref = WorldHeadPolicyRef::new(reference("policy")).map_err(|err| fail("policy", err))?;
        seed(&root, &policy_ref)?;
        let (signer_hex, request_path, authority_path, closure_path) = fixtures(temporary.path(), &policy_ref)?;
        run_promote(temporary.path(), &request_path, &authority_path, &closure_path, &signer_hex)?;
        Ok(Self {
            temporary,
            root,
            request_path,
            authority_path,
            closure_path,
            signer_hex,
        })
    }

    pub(super) fn path(&self) -> TestResult<&str> {
        path_str(self.temporary.path())
    }

    /// The promotion grant re-issued and re-signed as the operator grant `grant`.
    pub(super) fn operator_grant(
        &self,
        name: &str,
        grant: &signed::OperatorGrant<'_>,
    ) -> TestResult<std::path::PathBuf> {
        let path = self.temporary.path().join(name);
        signed::write_operator_authority(&self.authority_path, &path, grant)?;
        Ok(path)
    }

    pub(super) fn store(&self) -> TestResult<LocalRolloutLedger> {
        let storage = self.root.namespace(NamespaceKind::Storage).map_err(|err| fail("storage", err))?;
        LocalRolloutLedger::open(&storage).map_err(|err| fail("store", err))
    }
}
