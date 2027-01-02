//! Isolated ephemeral local dev cluster startup (`dev up`) and clean teardown (`dev down`).
//!
//! Emits `dev-ephemeral-startup-receipt-v1` strictly over `DevTrustAnchor` on isolated state
//! roots, isolated `0o700` keyrings, and an explicit loopback-only listener. Never invokes
//! production startup or writes production source trust.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

#[path = "lifecycle/setup.rs"]
mod setup;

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
    debug_assert!(!receipt.nodes.is_empty());
    debug_assert_eq!(receipt.trust, molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL);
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
    let node_ids = setup::resolve_dev_node_ids(input.nodes_count, &input.node_ids)?;
    setup::prepare_isolated_dev_root(&input.root, input.force)?;

    let listener_addr = match input.listener.as_deref() {
        Some(explicit) => String::from(explicit),
        None => setup::pick_ephemeral_loopback_listener()?,
    };
    let minted = setup::mint_dev_anchor_and_session(input, &listener_addr, &mut startup_clock)?;
    let nodes = setup::provision_dev_nodes(&input.root.join("state"), &node_ids, &listener_addr, &minted.anchor)?;

    let elapsed_ns = startup_clock.observe_monotonic()?.ticks;
    let elapsed_ms = u64::try_from(std::time::Duration::from_nanos(elapsed_ns).as_millis())
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("startup elapsed ms overflow: {err}")))?;
    let mut receipt = super::receipts::DevClusterStartupReceipt {
        schema: String::from(molten::delegation::isolation::DEV_EPHEMERAL_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from(minted.anchor.cluster_id()),
        anchor_ref: String::from(minted.anchor.anchor_ref()),
        state_root_ref: minted.state_root_ref,
        keyring_ref: minted.keyring_ref,
        ca_key_ref: minted.ca_key_ref,
        listener_addr,
        session_subject_ref: minted.session_subject_ref,
        startup_elapsed_ms: elapsed_ms,
        nodes,
        receipt_digest_blake3: String::new(),
    };
    receipt.receipt_digest_blake3 = super::receipts::compute_startup_receipt_digest(&receipt);

    let encoded = serde_json::to_vec_pretty(&receipt)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    super::receipts::write_atomic_restricted(&input.root.join(super::receipts::DEV_STARTUP_RECEIPT_FILE), &encoded)?;
    debug_assert_eq!(receipt.nodes.len(), node_ids.len());
    debug_assert!(receipt.receipt_digest_blake3.starts_with("blake3:"));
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
    debug_assert!(!state_dir.exists() && !keyring_dir.exists());
    debug_assert!(!receipt_file.exists());

    Ok(super::receipts::DevShutdownReceipt {
        schema: String::from(super::receipts::DEV_SHUTDOWN_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        cluster_id: String::from(anchor.cluster_id()),
        anchor_ref: String::from(anchor.anchor_ref()),
        stopped_nodes,
    })
}
