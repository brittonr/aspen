const MAX_DEV_CLUSTER_NODES: usize = 16;
const DEV_SESSION_TTL_SECS: u64 = 24 * 60 * 60;

pub(super) struct MintedDevSession {
    pub(super) anchor: molten::delegation::isolation::DevTrustAnchor,
    pub(super) state_root_ref: String,
    pub(super) keyring_ref: String,
    pub(super) ca_key_ref: String,
    pub(super) session_subject_ref: String,
}

fn issue_and_verify_dev_session_token(
    root: &std::path::Path,
    cluster_id: &str,
    anchor: &molten::delegation::isolation::DevTrustAnchor,
    startup_clock: &mut impl molten::world_witness::WallClock,
) -> molten::failures::Result<String> {
    let now_secs = molten::world_witness::WallClock::unix_seconds(startup_clock)?;
    let session_subject_ref =
        super::super::receipts::domain_blake3_ref("aspen.dev.session-subject.v1", cluster_id.as_bytes());
    let nonce_bytes = molten::daemon_core::random_staging_nonce()?;
    let nonce_ref = super::super::receipts::domain_blake3_ref("aspen.dev.session-nonce.v1", &nonce_bytes);
    let wire_token = anchor
        .issue_wire_token(&molten::delegation::isolation::TrustTokenIssueInput {
            subject_ref: &session_subject_ref,
            scope: super::super::receipts::DEV_SESSION_SCOPE,
            nonce_ref: &nonce_ref,
            expires_at_secs: now_secs.saturating_add(DEV_SESSION_TTL_SECS),
        })
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev wire token issuance failed: {err}")))?;
    let admitted = molten::delegation::isolation::admit_dev_wire_token(
        anchor,
        &wire_token,
        &molten::delegation::isolation::TrustAdmissionRequest {
            expected_subject_ref: &session_subject_ref,
            required_scope: super::super::receipts::DEV_SESSION_SCOPE,
            now_secs,
        },
    )
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev wire token self-check failed: {err}")))?;
    if admitted.receipt_schema != molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA
        || admitted.trust_label != molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL
    {
        return Err(molten::failures::Failure::invalid_harness("dev admission receipt domain invariant violated"));
    }
    super::super::receipts::write_atomic_restricted(
        &root.join(super::super::receipts::DEV_SESSION_TOKEN_REL),
        wire_token.as_bytes(),
    )?;
    debug_assert_eq!(admitted.trust_label, molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL);
    debug_assert!(!wire_token.is_empty());
    Ok(session_subject_ref)
}

pub(super) fn mint_dev_anchor_and_session(
    input: &super::super::args::DevUp,
    listener_addr: &str,
    startup_clock: &mut impl molten::world_witness::WallClock,
) -> molten::failures::Result<MintedDevSession> {
    let state_dir = input.root.join("state");
    let keyring_dir = input.root.join("keyring");
    std::fs::create_dir_all(&state_dir).map_err(molten::failures::Failure::from)?;
    super::super::receipts::create_restricted_dir(&keyring_dir)?;

    let ca_seed = molten::daemon_core::generate_ed25519_seed()?;
    super::super::receipts::write_atomic_restricted(
        &input.root.join(super::super::receipts::DEV_CA_KEY_REL),
        &ca_seed,
    )?;

    let canonical_root = std::fs::canonicalize(&input.root).map_err(molten::failures::Failure::from)?;
    let state_root_ref = super::super::receipts::domain_blake3_ref(
        "aspen.dev.state-root.v1",
        canonical_root.join("state").to_string_lossy().as_bytes(),
    );
    let keyring_ref = super::super::receipts::domain_blake3_ref(
        "aspen.dev.keyring.v1",
        canonical_root.join("keyring").to_string_lossy().as_bytes(),
    );
    let ca_key_ref = super::super::receipts::domain_blake3_ref("aspen.dev.ca-key.v1", &ca_seed);

    let anchor = molten::delegation::isolation::DevEphemeralCa::verify_and_mint(
        &molten::delegation::isolation::DevEphemeralAnchorInput {
            cluster_id: &input.cluster_id,
            state_root_ref: &state_root_ref,
            keyring_ref: &keyring_ref,
            listener_addr,
            ca_key_ref: &ca_key_ref,
        },
    )
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev trust anchor denied: {err}")))?;
    let session_subject_ref =
        issue_and_verify_dev_session_token(&input.root, &input.cluster_id, &anchor, startup_clock)?;
    debug_assert_eq!(anchor.cluster_id(), input.cluster_id);
    debug_assert!(ca_key_ref.starts_with("blake3:"));
    Ok(MintedDevSession {
        anchor,
        state_root_ref,
        keyring_ref,
        ca_key_ref,
        session_subject_ref,
    })
}

struct SingleNodeSpec<'a> {
    state_dir: &'a std::path::Path,
    idx: usize,
    node_id: &'a str,
    listener_addr: &'a str,
    anchor: &'a molten::delegation::isolation::DevTrustAnchor,
}

fn provision_single_dev_node(
    spec: SingleNodeSpec<'_>,
) -> molten::failures::Result<super::super::receipts::DevNodeStartupRecord> {
    let SingleNodeSpec {
        state_dir,
        idx,
        node_id,
        listener_addr,
        anchor,
    } = spec;
    let node_root = state_dir.join("nodes").join(node_id);
    let receipts_dir = node_root.join("receipts");
    std::fs::create_dir_all(&receipts_dir).map_err(molten::failures::Failure::from)?;
    let node_listener = if idx == 0 {
        listener_addr.to_owned()
    } else {
        pick_ephemeral_loopback_listener()?
    };
    let record = super::super::receipts::DevNodeStartupRecord {
        node_id: node_id.to_owned(),
        state_root: node_root.display().to_string(),
        listener_addr: node_listener,
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        status: String::from("running"),
    };
    let node_receipt_json = serde_json::to_vec_pretty(&serde_json::json!({
        "schema": molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA,
        "trust": molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL,
        "wire_domain": molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN,
        "cluster_id": anchor.cluster_id(),
        "anchor_ref": anchor.anchor_ref(),
        "node_id": record.node_id,
        "listener_addr": record.listener_addr,
        "status": record.status,
    }))
    .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    super::super::receipts::write_atomic_restricted(
        &receipts_dir.join(super::super::receipts::DEV_STARTUP_RECEIPT_FILE),
        &node_receipt_json,
    )?;
    debug_assert_eq!(record.node_id, node_id);
    debug_assert_eq!(record.status, "running");
    Ok(record)
}

pub(super) fn provision_dev_nodes(
    state_dir: &std::path::Path,
    node_ids: &[String],
    listener_addr: &str,
    anchor: &molten::delegation::isolation::DevTrustAnchor,
) -> molten::failures::Result<Vec<super::super::receipts::DevNodeStartupRecord>> {
    let mut nodes = Vec::with_capacity(node_ids.len());
    for (idx, node_id) in node_ids.iter().enumerate() {
        nodes.push(provision_single_dev_node(SingleNodeSpec {
            state_dir,
            idx,
            node_id,
            listener_addr,
            anchor,
        })?);
    }
    Ok(nodes)
}

pub(super) fn resolve_dev_node_ids(
    nodes_count: Option<u16>,
    explicit_ids: &[String],
) -> molten::failures::Result<Vec<String>> {
    if nodes_count.is_some() && !explicit_ids.is_empty() {
        return Err(molten::failures::Failure::invalid_harness("pass either --nodes <N> or --node <id>, not both"));
    }
    if let Some(count) = nodes_count {
        let count_usize = usize::from(count);
        if count_usize == 0 || count_usize > MAX_DEV_CLUSTER_NODES {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "dev up --nodes must be within 1..={MAX_DEV_CLUSTER_NODES} (got {count})"
            )));
        }
        return Ok((1..=count_usize).map(|idx| format!("dev-{idx}")).collect());
    }
    if explicit_ids.is_empty() {
        return Ok(vec![String::from("dev-1")]);
    }
    if explicit_ids.len() > MAX_DEV_CLUSTER_NODES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "dev up exceeds maximum {MAX_DEV_CLUSTER_NODES} nodes"
        )));
    }
    let mut seen = std::collections::BTreeSet::new();
    for id in explicit_ids {
        validate_node_slug(id)?;
        if !seen.insert(id.as_str()) {
            return Err(molten::failures::Failure::invalid_harness(format!("duplicate dev node id `{id}`")));
        }
    }
    debug_assert_eq!(seen.len(), explicit_ids.len());
    debug_assert!(!explicit_ids.is_empty() && explicit_ids.len() <= MAX_DEV_CLUSTER_NODES);
    Ok(explicit_ids.to_vec())
}

fn validate_node_slug(slug: &str) -> molten::failures::Result<()> {
    let has_valid_length = !slug.is_empty() && slug.len() <= 64;
    let has_path_hazard = slug.starts_with('.') || slug.contains("..");
    let has_valid_chars = slug.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    if !has_valid_length || has_path_hazard || !has_valid_chars {
        return Err(molten::failures::Failure::invalid_harness(format!("invalid dev node slug `{slug}`")));
    }
    Ok(())
}

pub(super) fn prepare_isolated_dev_root(root: &std::path::Path, force: bool) -> molten::failures::Result<()> {
    let prod_markers = [
        "source-gate-trust.json",
        "config.preserves",
        "startup-receipt.preserves",
    ];
    for marker in prod_markers {
        if root.join(marker).exists() {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "refusing dev up inside production state root containing `{marker}`"
            )));
        }
    }
    let receipt_path = root.join(super::super::receipts::DEV_STARTUP_RECEIPT_FILE);
    if receipt_path.exists() {
        if !force {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "ephemeral dev cluster already initialized at {}; run `dev down` or pass --force",
                root.display()
            )));
        }
        let state_dir = root.join("state");
        let keyring_dir = root.join("keyring");
        for dir in [&state_dir, &keyring_dir] {
            super::super::receipts::reject_if_symlink(dir)?;
            if dir.exists() {
                std::fs::remove_dir_all(dir).map_err(molten::failures::Failure::from)?;
            }
        }
        std::fs::remove_file(&receipt_path).map_err(molten::failures::Failure::from)?;
    }
    debug_assert!(!receipt_path.exists());
    debug_assert!(prod_markers.iter().all(|marker| !root.join(marker).exists()));
    Ok(())
}

pub(super) fn pick_ephemeral_loopback_listener() -> molten::failures::Result<String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(molten::failures::Failure::from)?;
    let addr = listener.local_addr().map_err(molten::failures::Failure::from)?;
    drop(listener);
    Ok(format!("127.0.0.1:{}", addr.port()))
}
