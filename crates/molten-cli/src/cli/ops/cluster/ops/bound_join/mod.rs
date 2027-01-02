//! Single-step `cluster join <join-token>` wired directly to C5's [`JoinToken`] and
//! capability-rooted [`DurableNonceStore`] in `molten-authority-shell`.
//!
//! Rejects unsigned `iroh_tickets::endpoint::EndpointTicket` and `iroh_blobs::ticket::BlobTicket`
//! payloads fail-closed, rejects concurrent double-redemption and post-restart replays via durable
//! nonce persistence, and onboards peers strictly as non-voting learners without Raft voter
//! promotion.
// r[impl molten.peer_bootstrap.single_step_cluster_join]

pub(crate) const LEARNER_ONBOARDING_RECEIPT_SCHEMA: &str = "aspen.cluster-learner-onboarding-receipt.v1";

#[derive(Debug, Clone)]
pub(crate) struct BoundClusterJoinInput {
    pub(crate) state_root: std::path::PathBuf,
    pub(crate) raw_token: String,
    pub(crate) node_id: String,
    pub(crate) audience: String,
    pub(crate) target_endpoint: String,
    pub(crate) wire_domain: String,
    pub(crate) config_epoch: u64,
    pub(crate) cluster_secret_ref: String,
    pub(crate) now_epoch: u64,
    pub(crate) promote_voter: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LearnerOnboardingReceipt {
    pub(crate) schema: String,
    pub(crate) token_id: String,
    pub(crate) audience: String,
    pub(crate) target_endpoint: String,
    pub(crate) node_id: String,
    pub(crate) admitted_role: String,
    pub(crate) config_epoch: u64,
    pub(crate) nonce_blake3: String,
    pub(crate) token_digest_blake3: String,
    pub(crate) committed_at_epoch: u64,
    pub(crate) is_voter_promotion_admitted: bool,
}

/// Issue a canonical C5 wire-encoded [`JoinToken`] (`aspen.join-token.v2:...`) for a non-voting
/// bootstrap role.
// r[impl molten.peer_bootstrap.single_step_cluster_join]
pub(crate) fn issue_bound_join_token_wire(
    input: &molten::delegation::nonce_store::BoundJoinTokenIssueInput<'_>,
) -> molten::failures::Result<String> {
    let token = molten::delegation::nonce_store::JoinToken::issue(input)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join token issuance denied: {err}")))?;
    Ok(token.encode_wire())
}

/// Parse a non-voting [`BootstrapJoinRole`], denying any Raft voter-promotion role fail-closed.
pub(crate) fn parse_bootstrap_role(
    raw: &str,
) -> molten::failures::Result<molten::delegation::nonce_store::BootstrapJoinRole> {
    molten::delegation::nonce_store::BootstrapJoinRole::parse(raw)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join role denied: {err}")))
}

/// Redeem a wire [`JoinToken`] against an existing [`DurableNonceStore`] (usable across concurrent
/// threads in-process), rejecting unsigned Iroh tickets and voter-promotion requests fail-closed.
// r[impl molten.peer_bootstrap.single_step_cluster_join]
pub(crate) fn redeem_bound_join_with_store(
    store: &molten::delegation::nonce_store::DurableNonceStore,
    raw_token: &str,
    request: &molten::delegation::nonce_store::JoinRedemptionRequest<'_>,
    promote_voter: bool,
) -> molten::failures::Result<molten::delegation::nonce_store::JoinAdmissionReceipt> {
    molten::delegation::nonce_store::reject_unsigned_iroh_ticket(raw_token)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join token denied: {err}")))?;
    let decoded = molten::delegation::nonce_store::JoinToken::decode_wire(raw_token)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join token denied: {err}")))?;
    if promote_voter {
        return Err(molten::failures::Failure::invalid_harness(decoded.refuse_voter_promotion().to_string()));
    }
    let receipt = store
        .redeem_wire_token(raw_token, request, request.now_epoch)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("cluster join denied: {err}")))?;
    if receipt.is_voter_promotion_admitted {
        return Err(molten::failures::Failure::invalid_harness(
            "cluster join invariant violated: voter promotion must never be admitted",
        ));
    }
    Ok(receipt)
}

/// Execute single-step `cluster join <join-token>` against a capability-rooted
/// [`DurableNonceStore`] under an exclusive cross-process `flock`, persisting nonce consumption
/// before onboarding the joining peer strictly as a non-voting learner.
// r[impl molten.peer_bootstrap.single_step_cluster_join]
pub(crate) fn redeem_bound_cluster_join(
    input: &BoundClusterJoinInput,
) -> molten::failures::Result<molten::delegation::nonce_store::JoinAdmissionReceipt> {
    molten::delegation::nonce_store::reject_unsigned_iroh_ticket(&input.raw_token)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join token denied: {err}")))?;
    let decoded = molten::delegation::nonce_store::JoinToken::decode_wire(&input.raw_token)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join token denied: {err}")))?;
    if input.promote_voter {
        return Err(molten::failures::Failure::invalid_harness(decoded.refuse_voter_promotion().to_string()));
    }

    std::fs::create_dir_all(&input.state_root).map_err(molten::failures::Failure::from)?;
    let _flock_guard = acquire_bound_join_flock(&input.state_root)?;

    let dir_root = molten::node_state::DirectoryRoot::open(&input.state_root)?;
    let config = molten::delegation::nonce_store::DurableNonceLedgerConfig {
        audience: &input.audience,
        target_endpoint: &input.target_endpoint,
        wire_domain: &input.wire_domain,
        cluster_secret_ref: &input.cluster_secret_ref,
    };
    let store = molten::delegation::nonce_store::DurableNonceStore::open(&dir_root, &config)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("durable nonce store error: {err}")))?;

    let request = molten::delegation::nonce_store::JoinRedemptionRequest {
        node_id: &input.node_id,
        expected_config_epoch: input.config_epoch,
        now_epoch: input.now_epoch,
    };
    let receipt = redeem_bound_join_with_store(&store, &input.raw_token, &request, input.promote_voter)?;
    debug_assert!(!receipt.is_voter_promotion_admitted);
    debug_assert_eq!(receipt.node_id, input.node_id);
    onboard_non_voting_learner(&input.state_root, &receipt)?;
    Ok(receipt)
}

fn onboard_non_voting_learner(
    state_root: &std::path::Path,
    receipt: &molten::delegation::nonce_store::JoinAdmissionReceipt,
) -> molten::failures::Result<()> {
    debug_assert!(!receipt.node_id.is_empty());
    let node_root = state_root.join("nodes").join(&receipt.node_id);
    if molten::daemon_core::inspect_node_lifecycle_state(&node_root) == molten::daemon_core::NodeLifecycleState::Empty {
        let _init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node_root,
            node_id: &receipt.node_id,
        })?;
    }
    let onboarding = LearnerOnboardingReceipt {
        schema: String::from(LEARNER_ONBOARDING_RECEIPT_SCHEMA),
        token_id: receipt.token_id.clone(),
        audience: receipt.audience.clone(),
        target_endpoint: receipt.target_endpoint.clone(),
        node_id: receipt.node_id.clone(),
        admitted_role: String::from(receipt.admitted_role.as_str()),
        config_epoch: receipt.config_epoch,
        nonce_blake3: receipt.nonce_blake3.clone(),
        token_digest_blake3: receipt.token_digest_blake3.clone(),
        committed_at_epoch: receipt.committed_at_epoch,
        is_voter_promotion_admitted: false,
    };
    let encoded = serde_json::to_vec_pretty(&onboarding)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    debug_assert!(!encoded.is_empty());
    super::book::write_atomic_0600(&node_root.join("learner-onboarding-receipt.json"), &encoded)
}

struct BoundJoinFlockGuard {
    file: std::fs::File,
}

impl Drop for BoundJoinFlockGuard {
    fn drop(&mut self) {
        let _ = rustix::fs::flock(&self.file, rustix::fs::FlockOperation::Unlock);
    }
}

fn acquire_bound_join_flock(state_root: &std::path::Path) -> molten::failures::Result<BoundJoinFlockGuard> {
    let lock_path = state_root.join(".bound-join.flock");
    if let Ok(meta) = std::fs::symlink_metadata(&lock_path)
        && meta.file_type().is_symlink()
    {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "bound join lock {} must not be a symlink",
            lock_path.display()
        )));
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let file = options.open(&lock_path).map_err(molten::failures::Failure::from)?;
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("failed to lock bound join store: {err}")))?;
    debug_assert!(lock_path.exists());
    debug_assert!(lock_path.starts_with(state_root));
    Ok(BoundJoinFlockGuard { file })
}
