//! Isolated ephemeral local dev cluster startup (`dev up`) and clean teardown (`dev down`).
//!
//! Emits `dev-ephemeral-startup-receipt-v1` strictly over `DevTrustAnchor` on isolated state
//! roots, isolated `0o700` keyrings, and an explicit loopback-only listener. Never invokes
//! production startup or writes production source trust.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

const MAX_DEV_CLUSTER_NODES: usize = 16;
const DEV_SESSION_TTL_SECS: u64 = 24 * 60 * 60;

pub(super) fn run_up(input: super::args::DevUp) -> molten::failures::Result<()> {
    let is_json = input.json;
    let receipt = dev_up_cluster(&input)?;
    if is_json {
        let text = serde_json::to_string_pretty(&receipt)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "dev up ok schema={} trust={} cluster={} nodes={} listener={} elapsed_ms={} anchor={}",
            receipt.schema,
            receipt.trust,
            receipt.cluster_id,
            receipt.nodes.len(),
            receipt.listener_addr,
            receipt.startup_elapsed_ms,
            receipt.anchor_ref,
        );
        for node in &receipt.nodes {
            println!(
                "  node={} status={} listener={} state_root={}",
                node.node_id, node.status, node.listener_addr, node.state_root
            );
        }
    }
    Ok(())
}

pub(super) fn run_down(input: super::args::DevDown) -> molten::failures::Result<()> {
    let is_json = input.json;
    let receipt = dev_down_cluster(&input)?;
    if is_json {
        let text = serde_json::to_string_pretty(&receipt)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "dev down ok schema={} trust={} cluster={} stopped_nodes={}",
            receipt.schema,
            receipt.trust,
            receipt.cluster_id,
            receipt.stopped_nodes.len(),
        );
    }
    Ok(())
}

/// Provision and start an isolated ephemeral local dev cluster over [`DevTrustAnchor`].
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]
pub(crate) fn dev_up_cluster(
    input: &super::args::DevUp,
) -> molten::failures::Result<super::receipts::DevClusterStartupReceipt> {
    let mut startup_clock = molten::world_witness::live_clock()?;
    super::receipts::reject_if_symlink(&input.root)?;
    let node_ids = resolve_dev_node_ids(input.nodes_count, &input.node_ids)?;
    prepare_isolated_dev_root(&input.root, input.force)?;

    let listener_addr = match input.listener.as_deref() {
        Some(explicit) => String::from(explicit),
        None => pick_ephemeral_loopback_listener()?,
    };

    let state_dir = input.root.join("state");
    let keyring_dir = input.root.join("keyring");
    std::fs::create_dir_all(&state_dir).map_err(molten::failures::Failure::from)?;
    super::receipts::create_restricted_dir(&keyring_dir)?;

    let ca_seed = molten::daemon_core::generate_ed25519_seed()?;
    super::receipts::write_atomic_restricted(&input.root.join(super::receipts::DEV_CA_KEY_REL), &ca_seed)?;

    let canonical_root = std::fs::canonicalize(&input.root).map_err(molten::failures::Failure::from)?;
    let state_root_ref = super::receipts::domain_blake3_ref(
        "aspen.dev.state-root.v1",
        canonical_root.join("state").to_string_lossy().as_bytes(),
    );
    let keyring_ref = super::receipts::domain_blake3_ref(
        "aspen.dev.keyring.v1",
        canonical_root.join("keyring").to_string_lossy().as_bytes(),
    );
    let ca_key_ref = super::receipts::domain_blake3_ref("aspen.dev.ca-key.v1", &ca_seed);

    let anchor = molten::delegation::isolation::DevEphemeralCa::verify_and_mint(
        &molten::delegation::isolation::DevEphemeralAnchorInput {
            cluster_id: &input.cluster_id,
            state_root_ref: &state_root_ref,
            keyring_ref: &keyring_ref,
            listener_addr: &listener_addr,
            ca_key_ref: &ca_key_ref,
        },
    )
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev trust anchor denied: {err}")))?;

    let now_secs = molten::world_witness::WallClock::unix_seconds(&mut startup_clock)?;
    let session_subject_ref =
        super::receipts::domain_blake3_ref("aspen.dev.session-subject.v1", input.cluster_id.as_bytes());
    let nonce_bytes = molten::daemon_core::random_staging_nonce()?;
    let nonce_ref = super::receipts::domain_blake3_ref("aspen.dev.session-nonce.v1", &nonce_bytes);
    let wire_token = anchor
        .issue_wire_token(&molten::delegation::isolation::TrustTokenIssueInput {
            subject_ref: &session_subject_ref,
            scope: super::receipts::DEV_SESSION_SCOPE,
            nonce_ref: &nonce_ref,
            expires_at_secs: now_secs.saturating_add(DEV_SESSION_TTL_SECS),
        })
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev wire token issuance failed: {err}")))?;

    let admitted = molten::delegation::isolation::admit_dev_wire_token(
        &anchor,
        &wire_token,
        &molten::delegation::isolation::TrustAdmissionRequest {
            expected_subject_ref: &session_subject_ref,
            required_scope: super::receipts::DEV_SESSION_SCOPE,
            now_secs,
        },
    )
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev wire token self-check failed: {err}")))?;
    if admitted.receipt_schema != molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA
        || admitted.trust_label != molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL
    {
        return Err(molten::failures::Failure::invalid_harness("dev admission receipt domain invariant violated"));
    }
    super::receipts::write_atomic_restricted(
        &input.root.join(super::receipts::DEV_SESSION_TOKEN_REL),
        wire_token.as_bytes(),
    )?;

    let mut nodes = Vec::with_capacity(node_ids.len());
    for (idx, node_id) in node_ids.iter().enumerate() {
        let node_root = state_dir.join("nodes").join(node_id);
        let receipts_dir = node_root.join("receipts");
        std::fs::create_dir_all(&receipts_dir).map_err(molten::failures::Failure::from)?;
        let node_listener = if idx == 0 {
            listener_addr.clone()
        } else {
            pick_ephemeral_loopback_listener()?
        };
        let record = super::receipts::DevNodeStartupRecord {
            node_id: node_id.clone(),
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
        super::receipts::write_atomic_restricted(
            &receipts_dir.join(super::receipts::DEV_STARTUP_RECEIPT_FILE),
            &node_receipt_json,
        )?;
        nodes.push(record);
    }

    let elapsed_ns = startup_clock.observe_monotonic()?.ticks;
    let elapsed_ms = u64::try_from(std::time::Duration::from_nanos(elapsed_ns).as_millis())
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("startup elapsed ms overflow: {err}")))?;
    let mut receipt = super::receipts::DevClusterStartupReceipt {
        schema: String::from(molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from(anchor.cluster_id()),
        anchor_ref: String::from(anchor.anchor_ref()),
        state_root_ref,
        keyring_ref,
        ca_key_ref,
        listener_addr,
        session_subject_ref,
        startup_elapsed_ms: elapsed_ms,
        nodes,
        receipt_digest_blake3: String::new(),
    };
    receipt.receipt_digest_blake3 = super::receipts::compute_startup_receipt_digest(&receipt);

    let encoded = serde_json::to_vec_pretty(&receipt)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    super::receipts::write_atomic_restricted(&input.root.join(super::receipts::DEV_STARTUP_RECEIPT_FILE), &encoded)?;
    Ok(receipt)
}

/// Cleanly tear down a verified ephemeral local dev cluster.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]
pub(crate) fn dev_down_cluster(
    input: &super::args::DevDown,
) -> molten::failures::Result<super::receipts::DevShutdownReceipt> {
    let receipt = super::receipts::load_and_verify_startup_receipt(&input.root)?;
    let anchor = super::receipts::reconstruct_dev_anchor(&input.root, &receipt)?;
    let stopped_nodes = receipt.nodes.iter().map(|node| node.node_id.clone()).collect();

    let state_dir = input.root.join("state");
    let keyring_dir = input.root.join("keyring");
    let receipt_file = input.root.join(super::receipts::DEV_STARTUP_RECEIPT_FILE);
    for dir in [&state_dir, &keyring_dir] {
        super::receipts::reject_if_symlink(dir)?;
        if dir.exists() {
            std::fs::remove_dir_all(dir).map_err(molten::failures::Failure::from)?;
        }
    }
    if receipt_file.exists() {
        std::fs::remove_file(&receipt_file).map_err(molten::failures::Failure::from)?;
    }

    Ok(super::receipts::DevShutdownReceipt {
        schema: String::from(super::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        cluster_id: String::from(anchor.cluster_id()),
        anchor_ref: String::from(anchor.anchor_ref()),
        stopped_nodes,
    })
}

fn resolve_dev_node_ids(nodes_count: Option<u16>, explicit_ids: &[String]) -> molten::failures::Result<Vec<String>> {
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
    Ok(explicit_ids.to_vec())
}

fn validate_node_slug(slug: &str) -> molten::failures::Result<()> {
    if slug.is_empty()
        || slug.len() > 64
        || slug.starts_with('.')
        || slug.contains("..")
        || !slug.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(molten::failures::Failure::invalid_harness(format!("invalid dev node slug `{slug}`")));
    }
    Ok(())
}

fn prepare_isolated_dev_root(root: &std::path::Path, force: bool) -> molten::failures::Result<()> {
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
    let receipt_path = root.join(super::receipts::DEV_STARTUP_RECEIPT_FILE);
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
            super::receipts::reject_if_symlink(dir)?;
            if dir.exists() {
                std::fs::remove_dir_all(dir).map_err(molten::failures::Failure::from)?;
            }
        }
        std::fs::remove_file(&receipt_path).map_err(molten::failures::Failure::from)?;
    }
    Ok(())
}

fn pick_ephemeral_loopback_listener() -> molten::failures::Result<String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(molten::failures::Failure::from)?;
    let addr = listener.local_addr().map_err(molten::failures::Failure::from)?;
    drop(listener);
    Ok(format!("127.0.0.1:{}", addr.port()))
}
