//! Verified bundle deployment into a running ephemeral local dev cluster (`dev deploy`).
//!
//! Authenticates strictly against the dev cluster's [`DevTrustAnchor`]
//! (`aspen.trust.dev-ephemeral.v1`) and denies any cross-domain or cross-cluster token fail-closed
//! before staging verified Mantle bundle artifacts.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]

use molten::delegation::isolation::DEV_RECEIPT_TRUST_LABEL;
use molten::delegation::isolation::DEV_TRUST_WIRE_DOMAIN;
use molten::delegation::isolation::TrustAdmissionRequest;
use molten::delegation::isolation::admit_dev_wire_token;

use super::args::DevDeploy;
use super::build::inspect_mantle_bundle;
use super::receipts::DEV_DEPLOY_RECEIPT_SCHEMA;
use super::receipts::DEV_SESSION_SCOPE;
use super::receipts::DEV_SESSION_TOKEN_REL;
use super::receipts::DevDeployReceipt;
use super::receipts::MAX_DEV_TOKEN_BYTES;
use super::receipts::current_unix_epoch_secs;
use super::receipts::load_and_verify_startup_receipt;
use super::receipts::read_bounded_regular_bytes;
use super::receipts::read_bounded_regular_text;
use super::receipts::reconstruct_dev_anchor;
use super::receipts::write_atomic_restricted;

const MAX_STAGED_BUNDLE_BYTES: u64 = 16 * 1024 * 1024;

pub(super) fn run_deploy(input: DevDeploy) -> molten::failures::Result<()> {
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
    Ok(())
}

/// Authenticate against the dev cluster's [`DevTrustAnchor`], verify the Mantle bundle, and stage
/// a canonical deployment receipt inside the isolated dev cluster state root.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
// r[impl molten.authority.trust_domain_isolation]
pub(crate) fn deploy_bundle_to_dev_cluster(input: &DevDeploy) -> molten::failures::Result<DevDeployReceipt> {
    let startup = load_and_verify_startup_receipt(&input.root)?;
    let anchor = reconstruct_dev_anchor(&input.root, &startup)?;

    let wire_token = match input.wire_token.as_deref() {
        Some(explicit) => String::from(explicit.trim()),
        None => read_bounded_regular_text(&input.root.join(DEV_SESSION_TOKEN_REL), MAX_DEV_TOKEN_BYTES)?
            .trim()
            .to_string(),
    };
    let now_secs = current_unix_epoch_secs()?;
    let admission = admit_dev_wire_token(&anchor, &wire_token, &TrustAdmissionRequest {
        expected_subject_ref: &startup.session_subject_ref,
        required_scope: DEV_SESSION_SCOPE,
        now_secs,
    })
    .map_err(|err| molten::failures::Failure::invalid_harness(format!("dev deploy token denied: {err}")))?;

    let build_receipt = inspect_mantle_bundle(Some(&input.bundle), None)?;
    let actor_name = input.actor.as_deref().unwrap_or(&build_receipt.bundle_name);
    validate_actor_slug(actor_name)?;

    let deploy_dir = input.root.join("state").join("deployments").join(actor_name);
    std::fs::create_dir_all(&deploy_dir).map_err(molten::failures::Failure::from)?;

    let bundle_bytes = read_bounded_regular_bytes(&input.bundle, MAX_STAGED_BUNDLE_BYTES)?;
    write_atomic_restricted(&deploy_dir.join("materialization-bundle.json"), &bundle_bytes)?;

    let target_nodes = startup.nodes.iter().map(|node| node.node_id.clone()).collect();
    let receipt = DevDeployReceipt {
        schema: String::from(DEV_DEPLOY_RECEIPT_SCHEMA),
        trust: String::from(DEV_RECEIPT_TRUST_LABEL),
        wire_domain: String::from(DEV_TRUST_WIRE_DOMAIN),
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
    write_atomic_restricted(&deploy_dir.join("dev-deploy-receipt.json"), &encoded)?;
    Ok(receipt)
}

fn validate_actor_slug(slug: &str) -> molten::failures::Result<()> {
    if slug.is_empty()
        || slug.len() > 128
        || slug.starts_with('.')
        || slug.contains("..")
        || !slug.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(molten::failures::Failure::invalid_harness(format!("invalid dev deploy actor slug `{slug}`")));
    }
    Ok(())
}
