//! Verified bundle deployment into a running ephemeral local dev cluster (`dev deploy`).
//!
//! Authenticates strictly against the dev cluster's [`DevTrustAnchor`]
//! (`aspen.trust.dev-ephemeral.v1`) and denies any cross-domain or cross-cluster token fail-closed
//! before staging verified Mantle bundle artifacts.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

const MAX_STAGED_BUNDLE_BYTES: u64 = 16 * 1024 * 1024;

pub(super) fn run_deploy(input: super::args::DevDeploy) -> molten::failures::Result<()> {
    let is_json = input.json;
    let receipt = deploy_bundle_to_dev_cluster(&input)?;
    if is_json {
        let text = serde_json::to_string_pretty(&receipt)
            .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
        println!("{text}");
    } else {
        println!(
            "dev deploy ok schema={} trust={} cluster={} actor={} bundle_ref={} nodes={}",
            receipt.schema,
            receipt.trust,
            receipt.cluster_id,
            receipt.actor_name,
            receipt.bundle_ref,
            receipt.target_nodes.len(),
        );
    }
    debug_assert!(!receipt.bundle_ref.is_empty());
    debug_assert_eq!(receipt.trust, molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL);
    Ok(())
}

/// Authenticate against the dev cluster's [`DevTrustAnchor`], verify the Mantle bundle, and stage
/// a canonical deployment receipt inside the isolated dev cluster state root.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]
pub(crate) fn deploy_bundle_to_dev_cluster(
    input: &super::args::DevDeploy,
) -> molten::failures::Result<super::receipts::DevDeployReceipt> {
    let startup = super::receipts::load_and_verify_startup_receipt(&input.root)?;
    let anchor = super::receipts::reconstruct_dev_anchor(&input.root, &startup)?;

    let wire_token = match input.wire_token.as_deref() {
        Some(explicit) => String::from(explicit.trim()),
        None => super::receipts::read_bounded_regular_text(
            &input.root.join(super::receipts::DEV_SESSION_TOKEN_REL),
            super::receipts::MAX_DEV_TOKEN_BYTES,
        )?
        .trim()
        .to_string(),
    };
    let now_secs = super::receipts::current_unix_epoch_secs()?;
    let admission = molten::delegation::isolation::admit_dev_wire_token(
        &anchor,
        &wire_token,
        &molten::delegation::isolation::TrustAdmissionRequest {
            expected_subject_ref: &startup.session_subject_ref,
            required_scope: super::receipts::DEV_SESSION_SCOPE,
            now_secs,
        },
    )
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev deploy token denied: {err}")))?;

    let build_receipt = super::compile::inspect_mantle_bundle(Some(&input.bundle), None)?;
    let actor_name = input.actor.as_deref().unwrap_or(&build_receipt.bundle_name);
    validate_actor_slug(actor_name)?;

    let deploy_dir = input.root.join("state").join("deployments").join(actor_name);
    std::fs::create_dir_all(&deploy_dir).map_err(molten::failures::Failure::from)?;

    let bundle_bytes = super::receipts::read_bounded_regular_bytes(&input.bundle, MAX_STAGED_BUNDLE_BYTES)?;
    super::receipts::write_atomic_restricted(&deploy_dir.join("materialization-bundle.json"), &bundle_bytes)?;

    let target_nodes = startup.nodes.iter().map(|node| node.node_id.clone()).collect();
    let receipt = super::receipts::DevDeployReceipt {
        schema: String::from(super::receipts::DEV_DEPLOY_RECEIPT_SCHEMA),
        trust: String::from(molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN),
        cluster_id: String::from(anchor.cluster_id()),
        anchor_ref: String::from(anchor.anchor_ref()),
        actor_name: String::from(actor_name),
        bundle_ref: build_receipt.bundle_ref,
        component_digest_blake3: build_receipt.final_portable_digest_blake3,
        target_nodes,
        deployment_dir: deploy_dir.display().to_string(),
        admission_nonce_ref: admission.nonce_ref,
    };
    let encoded = serde_json::to_vec_pretty(&receipt)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    super::receipts::write_atomic_restricted(&deploy_dir.join("dev-deploy-receipt.json"), &encoded)?;
    debug_assert_eq!(receipt.actor_name, actor_name);
    debug_assert!(deploy_dir.join("dev-deploy-receipt.json").exists());
    Ok(receipt)
}

fn validate_actor_slug(slug: &str) -> molten::failures::Result<()> {
    let has_valid_length = !slug.is_empty() && slug.len() <= 128;
    let has_path_hazard = slug.starts_with('.') || slug.contains("..");
    let has_valid_chars = slug.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    if !has_valid_length || has_path_hazard || !has_valid_chars {
        return Err(molten::failures::Failure::invalid_harness(format!("invalid dev deploy actor slug `{slug}`")));
    }
    Ok(())
}
