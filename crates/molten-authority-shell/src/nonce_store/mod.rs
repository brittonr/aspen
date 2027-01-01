//! Capability-rooted durable single-use [`JoinToken`] nonce persistence.
//!
//! Persists every two-phase nonce reservation (`Reserved` -> `Consumed`) atomically under an
//! exclusive leaf update lock inside a capability-rooted [`DirectoryRoot`] BEFORE credentials are
//! issued, preventing concurrent double-redemption and post-restart replay while strictly keeping
//! Raft voter promotion excluded from cluster join admission.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

mod codec;

pub use molten_capability_authority_core::onboarding::BOUND_JOIN_TOKEN_DOMAIN;
pub use molten_capability_authority_core::onboarding::BootstrapJoinRole;
pub use molten_capability_authority_core::onboarding::BoundJoinTokenIssueInput;
pub use molten_capability_authority_core::onboarding::BoundJoinVerificationContext;
pub use molten_capability_authority_core::onboarding::DurableNonceLedger;
pub use molten_capability_authority_core::onboarding::DurableNonceLedgerConfig;
pub use molten_capability_authority_core::onboarding::DurableNonceRecord;
pub use molten_capability_authority_core::onboarding::DurableNonceReservation;
pub use molten_capability_authority_core::onboarding::JOIN_TOKEN_WIRE_PREFIX;
pub use molten_capability_authority_core::onboarding::JoinAdmissionReceipt;
pub use molten_capability_authority_core::onboarding::JoinRedemptionRequest;
pub use molten_capability_authority_core::onboarding::JoinToken;
pub use molten_capability_authority_core::onboarding::JoinTokenDenial;
pub use molten_capability_authority_core::onboarding::NonceDisposition;
pub use molten_capability_authority_core::onboarding::reject_unsigned_iroh_ticket;

/// Version header for the persisted canonical nonce ledger file.
pub const DURABLE_NONCE_LEDGER_HEADER: &str = "aspen.durable-nonce-ledger.v1";
/// Default state-root ledger filename inside `NamespaceKind::Ledger`.
pub const DEFAULT_NONCE_LEDGER_FILE: &str = "join-token-nonces.v1";
/// Owner-only permissions for persisted durable nonce state.
const NONCE_LEDGER_UNIX_MODE: u32 = 0o600;

/// Typed error returned by [`DurableNonceStore`].
#[derive(Debug)]
#[octet::sealed_enum]
pub enum NonceStoreError {
    JoinDenied(JoinTokenDenial),
    Storage(molten_node_host::error::Failure),
    CorruptLedger(String),
    LockPoisoned,
}

impl core::fmt::Display for NonceStoreError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::JoinDenied(denial) => write!(formatter, "join token denied: {denial}"),
            Self::Storage(failure) => write!(formatter, "durable nonce store I/O error: {failure}"),
            Self::CorruptLedger(reason) => write!(formatter, "corrupt durable nonce ledger: {reason}"),
            Self::LockPoisoned => formatter.write_str("durable nonce store mutex poisoned"),
        }
    }
}

impl core::error::Error for NonceStoreError {}

impl From<JoinTokenDenial> for NonceStoreError {
    fn from(denial: JoinTokenDenial) -> Self {
        Self::JoinDenied(denial)
    }
}

impl From<molten_node_host::error::Failure> for NonceStoreError {
    fn from(failure: molten_node_host::error::Failure) -> Self {
        Self::Storage(failure)
    }
}

/// Capability-rooted, crash-safe durable store for single-use [`JoinToken`] nonces.
// r[impl molten.peer_bootstrap.single_step_cluster_join]
#[derive(Debug)]
pub struct DurableNonceStore {
    scope: molten_node_host::node_state::Scope,
    ledger_path: molten_node_host::node_state::RelativePath,
    ledger: std::sync::Mutex<DurableNonceLedger>,
}

impl DurableNonceStore {
    /// Open or rehydrate a durable nonce store inside `root`'s `ledger` namespace.
    ///
    /// Every previously persisted `Reserved` or `Consumed` record is rehydrated into the
    /// [`DurableNonceLedger`] fail-closed so post-restart replay is always denied.
    ///
    /// # Errors
    /// Returns [`NonceStoreError`] if `config` is invalid, the capability-rooted directory cannot
    /// be accessed, or an existing ledger file is corrupt.
    pub fn open(
        root: &molten_node_host::node_state::DirectoryRoot,
        config: &DurableNonceLedgerConfig<'_>,
    ) -> Result<Self, NonceStoreError> {
        let scope = root.ledger()?;
        let ledger_path = molten_node_host::node_state::RelativePath::parse(DEFAULT_NONCE_LEDGER_FILE)?;
        let mut ledger = DurableNonceLedger::new(config)?;
        let _lock = scope.lock_update(&ledger_path)?;
        if scope.try_exists(&ledger_path)? {
            let text = scope.read_to_string(&ledger_path, molten_node_host::node_state::MAX_NODE_SECRET_BYTES)?;
            for record in codec::decode_ledger_records(&text)? {
                ledger.rehydrate_persisted_record(record)?;
            }
        }
        Ok(Self {
            scope,
            ledger_path,
            ledger: std::sync::Mutex::new(ledger),
        })
    }

    /// Phase 1: verify `token`, reserve its nonce under an exclusive lock, and atomically persist
    /// the `Reserved` record BEFORE returning [`DurableNonceReservation`].
    ///
    /// Concurrent double-redemption and post-restart replay both fail closed.
    ///
    /// # Errors
    /// Returns [`NonceStoreError`] if token verification fails, the nonce is already reserved or
    /// consumed, or durable persistence fails.
    pub fn reserve_nonce(
        &self,
        token: &JoinToken,
        request: &JoinRedemptionRequest<'_>,
    ) -> Result<DurableNonceReservation, NonceStoreError> {
        let mut guard = self.ledger.lock().map_err(|_| NonceStoreError::LockPoisoned)?;
        let _file_lock = self.scope.lock_update(&self.ledger_path)?;
        let snapshot_before = guard.clone();
        let (reservation, _record) = guard.reserve_nonce(token, request)?;
        let encoded = codec::encode_ledger_records(&guard.records());
        if let Err(error) = self.scope.write_restricted(&self.ledger_path, encoded.as_bytes(), NONCE_LEDGER_UNIX_MODE) {
            *guard = snapshot_before;
            return Err(NonceStoreError::Storage(error));
        }
        Ok(reservation)
    }

    /// Phase 2: durably commit an active [`DurableNonceReservation`] to `Consumed` and emit a
    /// non-voting [`JoinAdmissionReceipt`].
    ///
    /// # Errors
    /// Returns [`NonceStoreError`] if the reservation does not match an active `Reserved` record
    /// or durable persistence fails.
    pub fn commit_reserved_nonce(
        &self,
        reservation: DurableNonceReservation,
        committed_at_epoch: u64,
    ) -> Result<JoinAdmissionReceipt, NonceStoreError> {
        let mut guard = self.ledger.lock().map_err(|_| NonceStoreError::LockPoisoned)?;
        let _file_lock = self.scope.lock_update(&self.ledger_path)?;
        let snapshot_before = guard.clone();
        let (receipt, _record) = guard.commit_reserved_nonce(reservation, committed_at_epoch)?;
        let encoded = codec::encode_ledger_records(&guard.records());
        if let Err(error) = self.scope.write_restricted(&self.ledger_path, encoded.as_bytes(), NONCE_LEDGER_UNIX_MODE) {
            *guard = snapshot_before;
            return Err(NonceStoreError::Storage(error));
        }
        Ok(receipt)
    }

    /// Decode a wire [`JoinToken`] (rejecting unsigned Iroh routing tickets and Raft voter
    /// promotion attempts fail-closed), durably reserve its nonce, and commit a non-voting
    /// [`JoinAdmissionReceipt`].
    ///
    /// # Errors
    /// Returns [`NonceStoreError`] fail-closed on any decoding, binding, replay, or storage error.
    pub fn redeem_wire_token(
        &self,
        raw_wire: &str,
        request: &JoinRedemptionRequest<'_>,
        committed_at_epoch: u64,
    ) -> Result<JoinAdmissionReceipt, NonceStoreError> {
        let token = JoinToken::decode_wire(raw_wire)?;
        let reservation = self.reserve_nonce(&token, request)?;
        self.commit_reserved_nonce(reservation, committed_at_epoch)
    }

    /// Return the total number of reserved/consumed nonces currently tracked.
    ///
    /// # Errors
    /// Returns [`NonceStoreError::LockPoisoned`] if the internal mutex is poisoned.
    pub fn entry_count(&self) -> Result<u64, NonceStoreError> {
        let guard = self.ledger.lock().map_err(|_| NonceStoreError::LockPoisoned)?;
        Ok(guard.entry_count())
    }

    /// Query the durable disposition (`Reserved` or `Consumed`) for `nonce_blake3`.
    ///
    /// # Errors
    /// Returns [`NonceStoreError::LockPoisoned`] if the internal mutex is poisoned.
    pub fn nonce_disposition(&self, nonce_blake3: &str) -> Result<Option<NonceDisposition>, NonceStoreError> {
        let guard = self.ledger.lock().map_err(|_| NonceStoreError::LockPoisoned)?;
        Ok(guard.nonce_disposition(nonce_blake3))
    }
}
