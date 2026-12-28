use super::args::IssueJoinToken;
use super::args::Join;
use super::ledger::JoinLedgerLock;
use super::ledger::JoinLedgerWire;
use super::ledger::JoinRedemptionWire;
use super::ledger::JoinTokenWire;
use super::ledger::MAX_JOIN_LEDGER_BYTES;
use super::ledger::MAX_JOIN_TOKEN_BYTES;
use super::ledger::current_unix_epoch_secs;
use super::ledger::read_bounded_regular_text;
use super::ledger::write_atomic_0600;

pub(super) fn issue_join_token(input: IssueJoinToken) -> molten::failures::Result<()> {
    let role =
        molten::delegation::JoinRole::parse(&input.role).map_err(molten::delegation::authority_kernel_failure)?;
    let token = molten::delegation::ClusterJoinToken::issue(&molten::delegation::JoinTokenIssueInput {
        token_id: &input.token_id,
        cluster_id: &input.cluster_id,
        role,
        expires_at_epoch: input.expires_at_epoch,
        nonce_blake3: &input.nonce_blake3,
        issuer_ref: &input.issuer_ref,
        cluster_secret_ref: &input.cluster_secret_ref,
    })
    .map_err(molten::delegation::authority_kernel_failure)?;
    let wire = JoinTokenWire {
        token_id: token.token_id,
        cluster_id: token.cluster_id,
        role: String::from(token.role.as_str()),
        expires_at_epoch: token.expires_at_epoch,
        nonce_blake3: token.nonce_blake3,
        issuer_ref: token.issuer_ref,
        digest_blake3: token.digest_blake3,
    };
    let encoded = serde_json::to_string_pretty(&wire)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    if let Some(out) = input.out.as_ref() {
        crate::cli::shared::io::write_file(out, &encoded)?;
    } else {
        println!("{encoded}");
    }
    Ok(())
}

pub(super) fn join(input: Join) -> molten::failures::Result<()> {
    let raw = read_bounded_regular_text(&input.token_file, MAX_JOIN_TOKEN_BYTES)?;
    let wire: JoinTokenWire = serde_json::from_str(&raw)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("invalid join token JSON: {err}")))?;
    let role = molten::delegation::JoinRole::parse(&wire.role).map_err(molten::delegation::authority_kernel_failure)?;
    let token = molten::delegation::ClusterJoinToken {
        token_id: wire.token_id,
        cluster_id: wire.cluster_id,
        role,
        expires_at_epoch: wire.expires_at_epoch,
        nonce_blake3: wire.nonce_blake3,
        issuer_ref: wire.issuer_ref,
        digest_blake3: wire.digest_blake3,
    };

    std::fs::create_dir_all(&input.state_root).map_err(molten::failures::Failure::from)?;
    let _ledger_lock = JoinLedgerLock::acquire(&input.state_root)?;

    let ledger_path = input.state_root.join("join-ledger.json");
    let mut ledger = molten::delegation::JoinTokenLedger::new(&input.cluster_id, &input.cluster_secret_ref)
        .map_err(molten::delegation::authority_kernel_failure)?;
    match std::fs::symlink_metadata(&ledger_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "join-ledger {} must not be a symlink",
                    ledger_path.display()
                )));
            }
            let ledger_raw = read_bounded_regular_text(&ledger_path, MAX_JOIN_LEDGER_BYTES)?;
            let saved: JoinLedgerWire = serde_json::from_str(&ledger_raw).map_err(|err| {
                molten::failures::Failure::invalid_harness(format!("invalid join-ledger JSON: {err}"))
            })?;
            if saved.cluster_id != input.cluster_id {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "join-ledger cluster_id `{}` does not match expected cluster `{}`",
                    saved.cluster_id, input.cluster_id
                )));
            }
            for rec in saved.redemptions {
                let rec_role = molten::delegation::JoinRole::parse(&rec.role)
                    .map_err(molten::delegation::authority_kernel_failure)?;
                ledger
                    .record_persisted_redemption(molten::delegation::JoinTokenRedemption {
                        token_id: rec.token_id,
                        cluster_id: rec.cluster_id,
                        node_id: rec.node_id,
                        role: rec_role,
                        nonce_blake3: rec.nonce_blake3,
                        redeemed_at_epoch: rec.redeemed_at_epoch,
                        token_digest_blake3: rec.token_digest_blake3,
                    })
                    .map_err(molten::delegation::authority_kernel_failure)?;
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(molten::failures::Failure::from(err)),
    }

    let now_epoch = match input.now_epoch {
        Some(epoch) => epoch,
        None => current_unix_epoch_secs()?,
    };
    let receipt = ledger
        .redeem(&token, &input.node_id, now_epoch)
        .map_err(molten::delegation::authority_kernel_failure)?;

    let persisted = JoinLedgerWire {
        cluster_id: input.cluster_id,
        redemptions: ledger
            .redemptions()
            .into_iter()
            .map(|r| JoinRedemptionWire {
                token_id: r.token_id,
                cluster_id: r.cluster_id,
                node_id: r.node_id,
                role: String::from(r.role.as_str()),
                nonce_blake3: r.nonce_blake3,
                redeemed_at_epoch: r.redeemed_at_epoch,
                token_digest_blake3: r.token_digest_blake3,
            })
            .collect(),
    };
    let encoded_ledger = serde_json::to_string_pretty(&persisted)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    write_atomic_0600(&ledger_path, encoded_ledger.as_bytes())?;

    let node_root = input.state_root.join("nodes").join(&input.node_id);
    if molten::daemon_core::inspect_node_lifecycle_state(&node_root) == molten::daemon_core::NodeLifecycleState::Empty {
        let _init = molten::daemon_core::init_local(&molten::daemon_core::InitInput {
            state_root: &node_root,
            node_id: &input.node_id,
        })?;
    }

    println!(
        "cluster join ok cluster={} node={} role={} token={} digest={}",
        receipt.cluster_id,
        receipt.node_id,
        receipt.role.as_str(),
        receipt.token_id,
        receipt.token_digest_blake3,
    );
    Ok(())
}
