//! Verified Mantle bundle readback and canonical inspection receipt (`dev build`).
//!
//! Performs zero `wasm32-unknown-unknown` cross-builds: inspects pinned Mantle materialization
//! bundles fail-closed, verifies cryptographic digests and portable-only invariants, and verifies
//! any co-located staged artifact bytes on disk.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]

const PUBLISHED_MANTLE_BUNDLE_SCHEMA: &str = "mantle-wasm-component-materialization-bundle-v1";
const MAX_DEV_BUNDLE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_STAGE_RECEIPTS: usize = 256;
const MAX_WIT_INPUTS: usize = 128;

#[derive(Debug, serde::Deserialize)]
struct MantleMemberObject {
    logical_path: String,
    digest_blake3: String,
    size_bytes: u64,
}

#[derive(Debug, serde::Deserialize)]
struct MantleStageReceiptEntry {
    stage_key: String,
    receipt_blake3: String,
    receipt: MantleMemberObject,
}

const fn absent_aot_value() -> Option<serde_json::Value> {
    None
}

#[derive(Debug, serde::Deserialize)]
struct PublishedMantleBundleView {
    schema: String,
    name: String,
    manifest_blake3: String,
    cohort_blake3: String,
    expected_octet_profile_blake3: String,
    expected_runtime_profile_blake3: String,
    wit_inputs: Vec<MantleMemberObject>,
    final_portable: MantleMemberObject,
    stage_receipts: Vec<MantleStageReceiptEntry>,
    #[serde(default = "absent_aot_value")]
    aot: Option<serde_json::Value>,
}

#[derive(Debug, serde::Deserialize)]
struct DevManifestPointer {
    bundle: std::path::PathBuf,
}

pub(super) fn run_build(input: super::args::DevBuild) -> molten::failures::Result<()> {
    let receipt = inspect_mantle_bundle(input.bundle.as_deref(), input.manifest.as_deref())?;
    let encoded = serde_json::to_string_pretty(&receipt)
        .map_err(|err| molten::failures::Failure::invalid_harness(err.to_string()))?;
    if let Some(out) = input.out.as_deref() {
        super::receipts::write_atomic_restricted(out, encoded.as_bytes())?;
    }
    if input.json {
        println!("{encoded}");
    } else {
        println!(
            "dev build ok schema={} name={} bundle_ref={} portable={} bytes={} wits={} stages={} verified_members={} cross_build={}",
            receipt.schema,
            receipt.bundle_name,
            receipt.bundle_ref,
            receipt.final_portable_digest_blake3,
            receipt.final_portable_bytes,
            receipt.wit_input_count,
            receipt.stage_receipt_count,
            receipt.verified_local_members,
            receipt.cross_build_invoked,
        );
    }
    debug_assert!(!encoded.is_empty());
    debug_assert!(!receipt.cross_build_invoked);
    Ok(())
}

/// Inspect and verify a pinned Mantle bundle from `--bundle` or `--manifest`, emitting a canonical
/// [`DevBuildReceipt`] without invoking any cross-build toolchain.
// r[impl molten.operator_workflow.dev_cluster_and_embedded_nickel]
pub(crate) fn inspect_mantle_bundle(
    bundle: Option<&std::path::Path>,
    manifest: Option<&std::path::Path>,
) -> molten::failures::Result<super::receipts::DevBuildReceipt> {
    let bundle_path = resolve_bundle_path(bundle, manifest)?;
    let raw = super::receipts::read_bounded_regular_text(&bundle_path, MAX_DEV_BUNDLE_BYTES)?;
    let parsed: PublishedMantleBundleView = serde_json::from_str(&raw).map_err(|err| {
        molten::failures::Failure::invalid_harness(format!("invalid Mantle materialization bundle JSON: {err}"))
    })?;
    validate_published_bundle(&parsed)?;
    let verified_local_members = verify_colocated_members(&bundle_path, &parsed)?;
    let identity_material = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        parsed.schema,
        parsed.name,
        parsed.manifest_blake3,
        parsed.cohort_blake3,
        parsed.expected_octet_profile_blake3,
        parsed.expected_runtime_profile_blake3,
        parsed.final_portable.digest_blake3,
        parsed.final_portable.size_bytes,
    );
    let bundle_ref = super::receipts::domain_blake3_ref(PUBLISHED_MANTLE_BUNDLE_SCHEMA, identity_material.as_bytes());
    debug_assert!(bundle_ref.starts_with("blake3:"));
    debug_assert!(!parsed.wit_inputs.is_empty());
    Ok(super::receipts::DevBuildReceipt {
        schema: String::from(super::receipts::DEV_MANTLE_BUILD_RECEIPT_SCHEMA),
        bundle_schema: parsed.schema,
        bundle_name: parsed.name,
        bundle_ref,
        manifest_blake3: format!("blake3:{}", parsed.manifest_blake3),
        cohort_blake3: format!("blake3:{}", parsed.cohort_blake3),
        final_portable_path: parsed.final_portable.logical_path,
        final_portable_digest_blake3: format!("blake3:{}", parsed.final_portable.digest_blake3),
        final_portable_bytes: parsed.final_portable.size_bytes,
        wit_input_count: parsed.wit_inputs.len(),
        stage_receipt_count: parsed.stage_receipts.len(),
        verified_local_members,
        cross_build_invoked: false,
    })
}

fn resolve_bundle_path(
    bundle: Option<&std::path::Path>,
    manifest: Option<&std::path::Path>,
) -> molten::failures::Result<std::path::PathBuf> {
    match (bundle, manifest) {
        (Some(bundle_path), None) => Ok(bundle_path.to_path_buf()),
        (None, Some(manifest_path)) => {
            super::receipts::reject_if_symlink(manifest_path)?;
            if manifest_path.is_dir() {
                return Ok(manifest_path.join("materialization-bundle.json"));
            }
            let text = super::receipts::read_bounded_regular_text(manifest_path, MAX_DEV_BUNDLE_BYTES)?;
            if let Ok(pointer) = serde_json::from_str::<DevManifestPointer>(&text) {
                let resolved = if pointer.bundle.is_absolute() {
                    pointer.bundle
                } else {
                    manifest_path.parent().unwrap_or_else(|| std::path::Path::new(".")).join(pointer.bundle)
                };
                return Ok(resolved);
            }
            Ok(manifest_path.to_path_buf())
        }
        (Some(_), Some(_)) => {
            Err(molten::failures::Failure::invalid_harness("pass either --bundle or --manifest, not both"))
        }
        (None, None) => Err(molten::failures::Failure::invalid_harness(
            "dev build requires --bundle <path> or --manifest <path>",
        )),
    }
}

fn validate_published_bundle(bundle: &PublishedMantleBundleView) -> molten::failures::Result<()> {
    if bundle.schema != PUBLISHED_MANTLE_BUNDLE_SCHEMA {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported Mantle bundle schema `{}`; expected `{PUBLISHED_MANTLE_BUNDLE_SCHEMA}`",
            bundle.schema
        )));
    }
    if bundle.name.trim().is_empty() || bundle.name.len() > 128 {
        return Err(molten::failures::Failure::invalid_harness("Mantle bundle name must be 1..=128 non-empty bytes"));
    }
    validate_raw_blake3_hex(DigestLabel("manifest_blake3"), &bundle.manifest_blake3)?;
    validate_raw_blake3_hex(DigestLabel("cohort_blake3"), &bundle.cohort_blake3)?;
    validate_raw_blake3_hex(DigestLabel("expected_octet_profile_blake3"), &bundle.expected_octet_profile_blake3)?;
    validate_raw_blake3_hex(DigestLabel("expected_runtime_profile_blake3"), &bundle.expected_runtime_profile_blake3)?;

    if bundle.aot.is_some() {
        return Err(molten::failures::Failure::invalid_harness(
            "published Mantle bundle includes unsupported precompiled AOT admission",
        ));
    }
    validate_member_object("final_portable", &bundle.final_portable)?;
    if bundle.wit_inputs.is_empty() || bundle.wit_inputs.len() > MAX_WIT_INPUTS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "Mantle bundle wit_inputs must be within 1..={MAX_WIT_INPUTS}"
        )));
    }
    for wit in &bundle.wit_inputs {
        validate_member_object("wit_input", wit)?;
    }
    if bundle.stage_receipts.is_empty() || bundle.stage_receipts.len() > MAX_STAGE_RECEIPTS {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "Mantle bundle stage_receipts must be within 1..={MAX_STAGE_RECEIPTS}"
        )));
    }
    for stage in &bundle.stage_receipts {
        if stage.stage_key.trim().is_empty() {
            return Err(molten::failures::Failure::invalid_harness("Mantle stage receipt has empty stage_key"));
        }
        validate_raw_blake3_hex(DigestLabel("stage.receipt_blake3"), &stage.receipt_blake3)?;
        validate_member_object("stage.receipt", &stage.receipt)?;
        if stage.receipt.digest_blake3 != stage.receipt_blake3 {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "Mantle stage `{}` receipt_blake3 differs from receipt.digest_blake3",
                stage.stage_key
            )));
        }
    }
    debug_assert_eq!(bundle.schema, PUBLISHED_MANTLE_BUNDLE_SCHEMA);
    debug_assert!(bundle.aot.is_none());
    Ok(())
}

fn validate_member_object(label: &str, member: &MantleMemberObject) -> molten::failures::Result<()> {
    if member.logical_path.trim().is_empty() {
        return Err(molten::failures::Failure::invalid_harness(format!("Mantle {label} missing logical_path")));
    }
    if member.size_bytes == 0 || member.size_bytes > MAX_DEV_BUNDLE_BYTES {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "Mantle {label} size_bytes {} out of bounds",
            member.size_bytes
        )));
    }
    validate_raw_blake3_hex(DigestLabel(label), &member.digest_blake3)
}

struct DigestLabel<'a>(&'a str);

fn validate_raw_blake3_hex(label: DigestLabel<'_>, hex_digest: &str) -> molten::failures::Result<()> {
    let label = label.0;
    let canonical = format!("blake3:{hex_digest}");
    molten::codec::validate_content_ref(&canonical)
        .map_err(|err| molten::failures::Failure::invalid_harness(format!("invalid BLAKE3 digest for {label}: {err}")))
}

fn verify_colocated_members(
    bundle_path: &std::path::Path,
    bundle: &PublishedMantleBundleView,
) -> molten::failures::Result<usize> {
    let Some(parent) = bundle_path.parent() else {
        return Ok(0);
    };
    let mut verified = 0usize;
    let portable_rel = tail_relative_segments(&bundle.final_portable.logical_path, 2);
    if let Some(rel) = portable_rel {
        let candidate = parent.join(rel);
        if candidate.exists() {
            verify_local_file_digest(&candidate, &bundle.final_portable)?;
            verified = verified.saturating_add(1);
        }
    }
    for wit in &bundle.wit_inputs {
        if let Some(rel) = tail_relative_segments(&wit.logical_path, 2) {
            let candidate = parent.join(rel);
            if candidate.exists() {
                verify_local_file_digest(&candidate, wit)?;
                verified = verified.saturating_add(1);
            }
        }
    }
    debug_assert!(verified <= bundle.wit_inputs.len().saturating_add(1));
    debug_assert!(parent.exists());
    Ok(verified)
}

fn tail_relative_segments(logical_path: &str, count: usize) -> Option<std::path::PathBuf> {
    let parts: Vec<&str> = logical_path.split('/').filter(|seg| !seg.is_empty()).collect();
    if parts.len() < count {
        return None;
    }
    let slice = &parts[parts.len().saturating_sub(count)..];
    if slice.iter().any(|seg| *seg == "." || *seg == "..") {
        return None;
    }
    let mut out = std::path::PathBuf::new();
    for seg in slice {
        out.push(seg);
    }
    Some(out)
}

fn verify_local_file_digest(path: &std::path::Path, expected: &MantleMemberObject) -> molten::failures::Result<()> {
    let bytes = super::receipts::read_bounded_regular_bytes(path, MAX_DEV_BUNDLE_BYTES)?;
    if (bytes.len() as u64) != expected.size_bytes {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "staged Mantle member {} size mismatch: expected {}, got {}",
            path.display(),
            expected.size_bytes,
            bytes.len()
        )));
    }
    let actual_hex = blake3::hash(&bytes).to_hex().to_string();
    if actual_hex != expected.digest_blake3 {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "staged Mantle member {} BLAKE3 mismatch: expected {}, got {actual_hex}",
            path.display(),
            expected.digest_blake3
        )));
    }
    debug_assert_eq!(bytes.len() as u64, expected.size_bytes);
    debug_assert_eq!(actual_hex, expected.digest_blake3);
    Ok(())
}
