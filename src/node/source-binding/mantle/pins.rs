//! `fleet-tcb-pins.json` manifest validation and `O_NOFOLLOW` CA directory verification.

/// Validates `fleet-tcb-pins.json` bytes (schema, optional kernel count floor, non-empty unique
/// `bundles`, traversal-free `.npkg` filenames, 64-lowercase-hex BLAKE3 digests, and non-dev
/// `lms_pubkey_blake3` if present) and returns their BLAKE3 hash.
pub fn validate_fleet_tcb_pins_bytes(bytes: &[u8]) -> crate::failures::Result<blake3::Hash> {
    parse_and_validate_fleet_tcb_pins_bytes(bytes).map(|(hash, _)| hash)
}

fn parse_and_validate_fleet_tcb_pins_bytes(
    bytes: &[u8],
) -> crate::failures::Result<(blake3::Hash, super::types::FleetTcbPinsManifest)> {
    if !u64::try_from(bytes.len()).is_ok_and(|len| len <= super::types::FLEET_TCB_PINS_MAX_BYTES) {
        return Err(super::super::invalid("fleet-tcb-pins.json exceeds 1 MiB bound"));
    }
    let manifest: super::types::FleetTcbPinsManifest = serde_json::from_slice(bytes)
        .map_err(|error| super::super::invalid(format!("fleet-tcb-pins.json parse failed: {error}")))?;
    if manifest.schema != super::types::FLEET_TCB_PINS_SCHEMA {
        return Err(super::super::invalid(format!(
            "unsupported fleet-tcb-pins.json schema: expected {}",
            super::types::FLEET_TCB_PINS_SCHEMA
        )));
    }
    if let Some(total_dual_isa_kernels) = manifest.total_dual_isa_kernels
        && total_dual_isa_kernels < super::types::FLEET_TCB_MIN_DUAL_ISA_KERNELS
    {
        return Err(super::super::invalid(format!(
            "fleet-tcb-pins.json dual-ISA kernel count {total_dual_isa_kernels} is below minimum {}",
            super::types::FLEET_TCB_MIN_DUAL_ISA_KERNELS
        )));
    }
    if let Some(lms_pubkey) = manifest.lms_pubkey_blake3.as_deref() {
        super::verify::validate_non_dev_lms_pubkey_blake3(
            lms_pubkey,
            crate::codec::FieldLabel("fleet-tcb-pins.json lms_pubkey_blake3"),
        )?;
    }
    if manifest.bundles.is_empty() {
        return Err(super::super::invalid("fleet-tcb-pins.json bundles list must be non-empty"));
    }
    if manifest.bundles.len() > super::types::MAX_FLEET_TCB_BUNDLES {
        return Err(super::super::invalid(format!(
            "fleet-tcb-pins.json bundle count {} exceeds maximum {}",
            manifest.bundles.len(),
            super::types::MAX_FLEET_TCB_BUNDLES
        )));
    }
    let mut seen_filenames = std::collections::BTreeSet::new();
    for bundle in &manifest.bundles {
        super::verify::validate_bundle_filename(&bundle.filename)?;
        if !seen_filenames.insert(bundle.filename.as_str()) {
            return Err(super::super::invalid(format!(
                "fleet-tcb-pins.json contains duplicate bundle filename {}",
                bundle.filename
            )));
        }
        let _expected =
            super::verify::decode_lower_hex::<32>(&bundle.blake3, crate::codec::FieldLabel("bundle blake3"))?;
        if let Some(lms_pubkey) = bundle.lms_pubkey_blake3.as_deref() {
            super::verify::validate_non_dev_lms_pubkey_blake3(
                lms_pubkey,
                crate::codec::FieldLabel("bundle lms_pubkey_blake3"),
            )?;
        }
    }
    debug_assert!(!manifest.bundles.is_empty());
    debug_assert_eq!(seen_filenames.len(), manifest.bundles.len());
    Ok((blake3::hash(bytes), manifest))
}

pub(super) fn verify_fleet_tcb_ca_dir(
    ca_dir: &cap_std::fs::Dir,
    pins_bytes: &[u8],
) -> crate::failures::Result<super::types::VerifiedFleetTcbCaDir> {
    let (pins_hash, manifest) = parse_and_validate_fleet_tcb_pins_bytes(pins_bytes)?;
    let mut total_bytes: u64 = 0;
    let mut derived_dual_isa_kernels: u64 = 0;
    let mut verified_bundles = Vec::with_capacity(manifest.bundles.len());
    for bundle in &manifest.bundles {
        let expected_bytes =
            super::verify::decode_lower_hex::<32>(&bundle.blake3, crate::codec::FieldLabel("bundle blake3"))?;
        let expected_hash = blake3::Hash::from_bytes(expected_bytes);
        let npkg_bytes = super::super::measure::read_regular_nofollow(
            ca_dir,
            &bundle.filename,
            super::types::FLEET_TCB_NPKG_MAX_BYTES,
        )
        .map_err(|error| {
            super::super::invalid(format!("fleet-tcb-pins.json bundle {} read failed: {error}", bundle.filename))
        })?;
        let bundle_len = u64::try_from(npkg_bytes.len())
            .map_err(|_| super::super::invalid("fleet-tcb-pins.json bundle size overflow"))?;
        total_bytes = total_bytes
            .checked_add(bundle_len)
            .ok_or_else(|| super::super::invalid("fleet-tcb-pins.json total bundle size overflow"))?;
        if total_bytes > super::types::FLEET_TCB_TOTAL_NPKG_MAX_BYTES {
            return Err(super::super::invalid("fleet-tcb-pins.json total bundle bytes exceed 512 MiB bound"));
        }
        let actual_hash = blake3::hash(&npkg_bytes);
        if actual_hash != expected_hash {
            return Err(super::super::invalid(format!(
                "mantle source trust npkg bundle {} BLAKE3 digest mismatch",
                bundle.filename
            )));
        }
        let verification = super::pkg::validate_npkg_v3_bytes(&npkg_bytes).map_err(|error| {
            super::super::invalid(format!("mantle source trust npkg bundle {} invalid: {error}", bundle.filename))
        })?;
        let bundle_dual_isa = u64::try_from(verification.nld1_entry_count / 2)
            .map_err(|_| super::super::invalid("fleet-tcb-pins.json derived dual-ISA kernel count overflow"))?;
        derived_dual_isa_kernels = derived_dual_isa_kernels
            .checked_add(bundle_dual_isa)
            .ok_or_else(|| super::super::invalid("fleet-tcb-pins.json derived dual-ISA kernel count overflow"))?;
        verified_bundles.push(super::types::VerifiedFleetTcbBundle {
            filename: bundle.filename.clone(),
            blake3_ref: crate::codec::content_ref_from_blake3_hash(verification.blake3),
            size_bytes: verification.size_bytes,
            nld1_entry_count: verification.nld1_entry_count,
        });
    }
    let effective_dual_isa_kernels = manifest.total_dual_isa_kernels.unwrap_or(derived_dual_isa_kernels);
    if effective_dual_isa_kernels < super::types::FLEET_TCB_MIN_DUAL_ISA_KERNELS {
        return Err(super::super::invalid(format!(
            "fleet-tcb-pins.json dual-ISA kernel count {effective_dual_isa_kernels} is below minimum {}",
            super::types::FLEET_TCB_MIN_DUAL_ISA_KERNELS
        )));
    }
    debug_assert_eq!(verified_bundles.len(), manifest.bundles.len());
    debug_assert!(total_bytes <= super::types::FLEET_TCB_TOTAL_NPKG_MAX_BYTES);
    Ok(super::types::VerifiedFleetTcbCaDir {
        pins_hash,
        verified_bundles,
        non_claims: super::types::MantleAdmissionNonClaims::STRUCTURAL_AND_BLAKE3_ONLY,
    })
}
