pub(super) fn issue_join_token(input: super::args::IssueJoinToken) -> molten::failures::Result<()> {
    if input.target_endpoint.is_some() || input.config_epoch.is_some() || input.wire_domain.is_some() {
        let role = super::enroll::parse_bootstrap_role(&input.role)?;
        let target_endpoint = input.target_endpoint.as_deref().ok_or_else(|| {
            molten::failures::Failure::invalid_harness("bound join token issuance requires `--target-endpoint`")
        })?;
        let config_epoch = input.config_epoch.unwrap_or(1);
        let wire_domain =
            input.wire_domain.as_deref().unwrap_or(molten::delegation::isolation::PRODUCTION_TRUST_WIRE_DOMAIN);
        let wire =
            super::enroll::issue_bound_join_token_wire(&molten::delegation::nonce_store::BoundJoinTokenIssueInput {
                token_id: &input.token_id,
                audience: &input.cluster_id,
                target_endpoint,
                role,
                config_epoch,
                expires_at_epoch: input.expires_at_epoch,
                nonce_blake3: &input.nonce_blake3,
                issuer_ref: &input.issuer_ref,
                wire_domain,
                cluster_secret_ref: &input.cluster_secret_ref,
            })?;
        if let Some(out) = input.out.as_ref() {
            crate::app::shared::io::write_file(out, &wire)?;
        } else {
            println!("{wire}");
        }
        debug_assert!(!wire.is_empty());
        return Ok(());
    }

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
    let wire = super::book::JoinTokenWire {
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
    debug_assert!(!encoded.is_empty());
    if let Some(out) = input.out.as_ref() {
        crate::app::shared::io::write_file(out, &encoded)?;
    } else {
        println!("{encoded}");
    }
    Ok(())
}

// r[impl molten.peer_bootstrap.single_step_cluster_join]
pub(super) fn join(input: super::args::Join) -> molten::failures::Result<()> {
    let raw = load_raw_join_token(input.join_token.as_deref(), input.token_file.as_deref())?;
    molten::delegation::nonce_store::reject_unsigned_iroh_ticket(&raw)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("join token denied: {err}")))?;
    if input.promote_voter {
        return Err(molten::failures::Failure::invalid_harness(
            "cluster join token cannot confer Raft voter promotion authority",
        ));
    }

    let is_bound_wire = raw.trim_start().starts_with(molten::delegation::nonce_store::JOIN_TOKEN_WIRE_PREFIX)
        || input.target_endpoint.is_some()
        || input.config_epoch.is_some()
        || input.wire_domain.is_some();
    if is_bound_wire {
        let now_epoch = match input.now_epoch {
            Some(epoch) => epoch,
            None => super::book::current_unix_epoch_secs()?,
        };
        let target_endpoint = input.target_endpoint.ok_or_else(|| {
            molten::failures::Failure::invalid_harness("bound cluster join requires `--target-endpoint`")
        })?;
        let receipt = super::enroll::redeem_bound_cluster_join(&super::enroll::BoundClusterJoinInput {
            state_root: input.state_root,
            raw_token: raw,
            node_id: input.node_id,
            audience: input.cluster_id,
            target_endpoint,
            wire_domain: input
                .wire_domain
                .unwrap_or_else(|| String::from(molten::delegation::isolation::PRODUCTION_TRUST_WIRE_DOMAIN)),
            config_epoch: input.config_epoch.unwrap_or(1),
            cluster_secret_ref: input.cluster_secret_ref,
            now_epoch,
            promote_voter: input.promote_voter,
        })?;
        debug_assert!(!receipt.is_voter_promotion_admitted);
        debug_assert!(!receipt.token_id.is_empty());
        return emit_bound_join_receipt(&receipt, input.json);
    }

    join_legacy_json(input, &raw)
}

fn emit_bound_join_receipt(
    receipt: &molten::delegation::nonce_store::JoinAdmissionReceipt,
    json: bool,
) -> molten::failures::Result<()> {
    debug_assert!(!receipt.token_id.is_empty());
    debug_assert!(!receipt.is_voter_promotion_admitted);
    if json {
        let payload = serde_json::json!({
            "token_id": receipt.token_id, "audience": receipt.audience, "target_endpoint": receipt.target_endpoint,
            "node_id": receipt.node_id, "role": receipt.admitted_role.as_str(), "config_epoch": receipt.config_epoch,
            "nonce_blake3": receipt.nonce_blake3, "digest_blake3": receipt.token_digest_blake3,
            "voter_promotion_admitted": receipt.is_voter_promotion_admitted,
        });
        let text = serde_json::to_string_pretty(&payload)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "cluster join ok audience={} node={} role={} epoch={} token={} voter_promotion={} digest={}",
            receipt.audience,
            receipt.node_id,
            receipt.admitted_role.as_str(),
            receipt.config_epoch,
            receipt.token_id,
            receipt.is_voter_promotion_admitted,
            receipt.token_digest_blake3,
        );
    }
    Ok(())
}

fn load_raw_join_token(
    positional: Option<&str>,
    token_file: Option<&std::path::Path>,
) -> molten::failures::Result<String> {
    match (positional, token_file) {
        (Some(_), Some(_)) => {
            Err(molten::failures::Failure::invalid_harness("pass either `<join-token>` or `--token-file`, not both"))
        }
        (None, None) => {
            Err(molten::failures::Failure::invalid_harness("cluster join requires `<join-token>` or `--token-file`"))
        }
        (None, Some(path)) => super::book::read_bounded_regular_text(path, super::book::MAX_JOIN_TOKEN_BYTES),
        (Some(raw), None) => {
            let trimmed = raw.trim();
            if trimmed.starts_with(molten::delegation::nonce_store::JOIN_TOKEN_WIRE_PREFIX)
                || molten::delegation::nonce_store::reject_unsigned_iroh_ticket(trimmed).is_err()
            {
                return Ok(String::from(trimmed));
            }
            let as_path = std::path::Path::new(trimmed);
            if as_path.exists() {
                return super::book::read_bounded_regular_text(as_path, super::book::MAX_JOIN_TOKEN_BYTES);
            }
            Ok(String::from(trimmed))
        }
    }
}

fn load_legacy_join_ledger(
    ledger_path: &std::path::Path,
    config: molten::delegation::JoinTokenLedgerConfig<'_>,
) -> molten::failures::Result<molten::delegation::JoinTokenLedger> {
    let cluster_id = config.cluster_id;
    let mut ledger =
        molten::delegation::JoinTokenLedger::new(config).map_err(molten::delegation::authority_kernel_failure)?;
    match std::fs::symlink_metadata(ledger_path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "join-ledger {} must not be a symlink",
                    ledger_path.display()
                )));
            }
            let ledger_raw = super::book::read_bounded_regular_text(ledger_path, super::book::MAX_JOIN_LEDGER_BYTES)?;
            let saved: super::book::JoinLedgerWire = serde_json::from_str(&ledger_raw).map_err(|err| {
                molten::failures::Failure::invalid_harness(format!("invalid join-ledger JSON: {err}"))
            })?;
            if saved.cluster_id != cluster_id {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "join-ledger cluster_id `{}` does not match expected cluster `{cluster_id}`",
                    saved.cluster_id
                )));
            }
            debug_assert_eq!(saved.cluster_id, cluster_id);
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
    debug_assert!(!cluster_id.is_empty());
    Ok(ledger)
}

fn persist_legacy_join_ledger(
    ledger_path: &std::path::Path,
    cluster_id: String,
    ledger: &molten::delegation::JoinTokenLedger,
) -> molten::failures::Result<()> {
    debug_assert!(!cluster_id.is_empty());
    let persisted = super::book::JoinLedgerWire {
        cluster_id,
        redemptions: ledger
            .redemptions()
            .into_iter()
            .map(|r| super::book::JoinRedemptionWire {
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
    debug_assert!(!encoded_ledger.is_empty());
    super::book::write_atomic_0600(ledger_path, encoded_ledger.as_bytes())
}

fn join_legacy_json(input: super::args::Join, raw: &str) -> molten::failures::Result<()> {
    let wire: super::book::JoinTokenWire = serde_json::from_str(raw)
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
    let _ledger_lock = super::book::JoinLedgerLock::acquire(&input.state_root)?;
    let ledger_path = input.state_root.join("join-ledger.json");
    let mut ledger = load_legacy_join_ledger(&ledger_path, molten::delegation::JoinTokenLedgerConfig {
        cluster_id: &input.cluster_id,
        cluster_secret_ref: &input.cluster_secret_ref,
    })?;
    let now_epoch = match input.now_epoch {
        Some(epoch) => epoch,
        None => super::book::current_unix_epoch_secs()?,
    };
    let receipt = ledger
        .redeem(&token, &input.node_id, now_epoch)
        .map_err(molten::delegation::authority_kernel_failure)?;
    debug_assert_eq!(receipt.node_id, input.node_id);
    persist_legacy_join_ledger(&ledger_path, input.cluster_id, &ledger)?;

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
    debug_assert!(ledger_path.exists());
    Ok(())
}
