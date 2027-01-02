//! Malformed `.npkg v3` container, proof-table, NLD1, and ELF64 W^X/split-brain rejection tests.

fn read_le_usize(bytes: &[u8], start: usize, label: &str) -> usize {
    let raw = u64::from_le_bytes(bytes[start..start + 8].try_into().expect(label));
    usize::try_from(raw).expect(label)
}

fn mutate_and_reseal(base: &[u8], mutate: impl FnOnce(&mut [u8])) -> Vec<u8> {
    let mut copy = base.to_vec();
    mutate(&mut copy);
    super::pkgbuild::reseal_npkg_v3_headers(&mut copy);
    copy
}

fn mutate_nld1_and_reseal(
    base: &[u8],
    table_offset_bytes: usize,
    nld1_span: (usize, usize),
    mutate: impl FnOnce(&mut [u8]),
) -> Vec<u8> {
    let (nld1_abs, nld1_len) = nld1_span;
    let mut copy = base.to_vec();
    mutate(&mut copy[nld1_abs..nld1_abs + nld1_len]);
    super::pkgbuild::seal_nld1_internal_digest(&mut copy[nld1_abs..nld1_abs + nld1_len]);
    let proof_hash = blake3::hash(&copy[nld1_abs..nld1_abs + nld1_len]);
    copy[table_offset_bytes + 16 + 128..table_offset_bytes + 16 + 160].copy_from_slice(proof_hash.as_bytes());
    super::pkgbuild::reseal_npkg_v3_headers(&mut copy);
    copy
}

fn build_raw_header_tamper_cases(valid_base: &[u8]) -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let mut padded_fake = vec![0u8; 600];
    padded_fake[0..8].copy_from_slice(super::super::crown::NPKG_V3_MAGIC);
    padded_fake[8..12].copy_from_slice(&super::super::crown::NPKG_VERSION_V3.to_le_bytes());
    padded_fake[12..16].copy_from_slice(&super::super::crown::NPKG_FLAG_HAS_PROOF_TABLE.to_le_bytes());
    padded_fake[240..248].copy_from_slice(&600u64.to_le_bytes());
    padded_fake[576..584].copy_from_slice(super::super::crown::NPTB_V1_MAGIC);
    padded_fake[584..588].copy_from_slice(super::super::crown::NLD1_MAGIC);
    padded_fake[588..592].copy_from_slice(&[1, 2, 3, 4]);

    let mut unprefixed_ext_hash = valid_base.to_vec();
    let raw_ext_hash = blake3::hash(&unprefixed_ext_hash[512..576]);
    unprefixed_ext_hash[448..480].copy_from_slice(raw_ext_hash.as_bytes());
    let hdr_hash = blake3::hash(&unprefixed_ext_hash[0..480]);
    unprefixed_ext_hash[480..512].copy_from_slice(hdr_hash.as_bytes());

    let mut bad_hdr_hash = valid_base.to_vec();
    bad_hdr_hash[480] ^= 0x01;

    let mut bad_table_hash = valid_base.to_vec();
    bad_table_hash[544] ^= 0x01;
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(super::super::crown::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bad_table_hash[512..576]);
    bad_table_hash[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let table_hdr_hash = blake3::hash(&bad_table_hash[0..480]);
    bad_table_hash[480..512].copy_from_slice(table_hdr_hash.as_bytes());

    debug_assert!(valid_base.len() >= 576);
    debug_assert_ne!(bad_hdr_hash, valid_base);
    vec![
        (
            "spoofed-18-byte-fake",
            b"NPKG\x03\x00\x00\x00NPTB\x01\x00\x00\x00NLD1\x01\x02\x03\x04".to_vec(),
            "below required 576-byte header",
        ),
        ("padded-substring-fake", padded_fake, "ext_hdr_blake3 digest mismatch"),
        ("unprefixed-ext-hdr-blake3", unprefixed_ext_hash, "ext_hdr_blake3 digest mismatch"),
        ("bad-header-blake3", bad_hdr_hash, "header_blake3 digest mismatch"),
        ("bad-proof-table-blake3", bad_table_hash, "proof_table_blake3 digest mismatch"),
    ]
}

fn build_header_mutation_cases(valid_base: &[u8]) -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let bad_len_val = (valid_base.len() as u64) + 8;
    let mut cases = build_raw_header_tamper_cases(valid_base);
    let base_count = cases.len();
    cases.extend([
        (
            "wrong-magic",
            mutate_and_reseal(valid_base, |b| b[0..8].copy_from_slice(b"NPKG\x02\x00\x00\x00")),
            "header magic",
        ),
        (
            "wrong-version",
            mutate_and_reseal(valid_base, |b| b[8..12].copy_from_slice(&2u32.to_le_bytes())),
            "unsupported npkg bundle version",
        ),
        (
            "missing-proof-table-flag",
            mutate_and_reseal(valid_base, |b| b[12..16].copy_from_slice(&0u32.to_le_bytes())),
            "NPKG_FLAG_HAS_PROOF_TABLE",
        ),
        (
            "bad-base-reserved",
            mutate_and_reseal(valid_base, |b| b[248..256].copy_from_slice(&1u64.to_le_bytes())),
            "reserved field [248..256]",
        ),
        (
            "bad-total-file-len",
            mutate_and_reseal(valid_base, |b| b[240..248].copy_from_slice(&bad_len_val.to_le_bytes())),
            "total_file_len mismatch",
        ),
        (
            "zero-proof-entries",
            mutate_and_reseal(valid_base, |b| b[528..532].copy_from_slice(&0u32.to_le_bytes())),
            "proof_entry_count",
        ),
        (
            "bad-verification-depth",
            mutate_and_reseal(valid_base, |b| b[536..540].copy_from_slice(&2u32.to_le_bytes())),
            "verification_depth",
        ),
        (
            "bad-ext-reserved",
            mutate_and_reseal(valid_base, |b| b[540..544].copy_from_slice(&1u32.to_le_bytes())),
            "ext_reserved",
        ),
    ]);
    debug_assert_eq!(cases.len(), base_count.saturating_add(8));
    debug_assert!(bad_len_val > valid_base.len() as u64);
    cases
}

fn build_bad_nld1_internal(valid_base: &[u8], table_offset_bytes: usize, nld1_span: (usize, usize)) -> Vec<u8> {
    let mut bad_nld1_internal = valid_base.to_vec();
    bad_nld1_internal[nld1_span.0 + 64] ^= 0x01;
    let resealed_entry_b3 = blake3::hash(&bad_nld1_internal[nld1_span.0..nld1_span.0 + nld1_span.1]);
    bad_nld1_internal[table_offset_bytes + 16 + 128..table_offset_bytes + 16 + 160]
        .copy_from_slice(resealed_entry_b3.as_bytes());
    super::pkgbuild::reseal_npkg_v3_headers(&mut bad_nld1_internal);
    bad_nld1_internal
}

fn build_proof_mutation_cases(valid_base: &[u8]) -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let table_offset_bytes = read_le_usize(valid_base, 512, "offset");
    let first_nld1_rel = read_le_usize(valid_base, table_offset_bytes + 16 + 160, "nld1 off");
    let nld1_span = (
        table_offset_bytes + first_nld1_rel,
        read_le_usize(valid_base, table_offset_bytes + 16 + 168, "nld1 len"),
    );
    let bad_nld1_internal = build_bad_nld1_internal(valid_base, table_offset_bytes, nld1_span);
    debug_assert!(table_offset_bytes >= 576);
    debug_assert!(nld1_span.1 > 0);

    vec![
        (
            "bad-nptb-magic",
            mutate_and_reseal(valid_base, |b| {
                b[table_offset_bytes..table_offset_bytes + 8].copy_from_slice(b"NPTB\x02\x00\x00\x00")
            }),
            "NPTB proof table missing",
        ),
        (
            "bad-entry-depth",
            mutate_and_reseal(valid_base, |b| {
                b[table_offset_bytes + 16 + 184..table_offset_bytes + 16 + 188].copy_from_slice(&2u32.to_le_bytes());
            }),
            "entry verification_depth",
        ),
        (
            "bad-entry-reserved",
            mutate_and_reseal(valid_base, |b| {
                b[table_offset_bytes + 16 + 188..table_offset_bytes + 16 + 192].copy_from_slice(&1u32.to_le_bytes());
            }),
            "entry_reserved",
        ),
        (
            "overlapping-nld1",
            mutate_and_reseal(valid_base, |b| {
                let entry0 = b[table_offset_bytes + 16..table_offset_bytes + 16 + 256].to_vec();
                b[table_offset_bytes + 16 + 256..table_offset_bytes + 16 + 512].copy_from_slice(&entry0);
            }),
            "overlapping NLD1",
        ),
        (
            "bad-nld1-flags",
            mutate_nld1_and_reseal(valid_base, table_offset_bytes, nld1_span, |n| {
                n[6..8].copy_from_slice(&1u16.to_le_bytes())
            }),
            "NLD1 flags must be 0",
        ),
        (
            "zero-delta-decls",
            mutate_nld1_and_reseal(valid_base, table_offset_bytes, nld1_span, |n| {
                n[44..48].copy_from_slice(&0u32.to_le_bytes())
            }),
            "zero delta declarations",
        ),
        (
            "all-zero-nld1-payload",
            mutate_nld1_and_reseal(valid_base, table_offset_bytes, nld1_span, |n| {
                n[super::super::crown::NLD1_HEADER_SIZE..].fill(0);
            }),
            "all-zero",
        ),
        ("bad-nld1-internal-digest", bad_nld1_internal, "NLD1 internal payload BLAKE3 header digest mismatch"),
        (
            "bad-nld1-proof-blake3",
            mutate_and_reseal(valid_base, |b| b[table_offset_bytes + 16 + 128] ^= 0x01),
            "proof_blake3 digest mismatch",
        ),
    ]
}

#[test]
fn mantle_v2_rejects_spoofed_18_byte_and_malformed_576_byte_npkg_v3_containers() {
    let valid_base = super::pkgbuild::build_valid_npkg_v3(b"base-valid-npkg", 2);
    let mut cases = build_header_mutation_cases(&valid_base);
    cases.extend(build_proof_mutation_cases(&valid_base));

    for (label, bad_npkg, expected_err) in cases {
        let fixture = super::MantleFixture::new(&format!("mantle-v2-npkg-{label}"));
        std::fs::write(fixture.ca_dir.join("bad.npkg"), &bad_npkg).expect("write bad npkg");
        let pins = serde_json::json!({
            "schema": super::super::crown::FLEET_TCB_PINS_SCHEMA,
            "total_dual_isa_kernels": 36,
            "bundles": [
                {
                    "filename": "bad.npkg",
                    "blake3": blake3::hash(&bad_npkg).to_hex().as_str(),
                }
            ],
        });
        std::fs::write(&fixture.pins_file, serde_json::to_vec(&pins).expect("serialize pins")).expect("write pins");
        let trust_bytes = serde_json::to_vec(&fixture.seal_for_selected()).expect("serialize trust");
        let trusted_keys = fixture.trusted_pubkeys();
        let err = format!(
            "{:?}",
            super::super::crown::admission::admit_measured_with_fs(
                &trust_bytes,
                super::super::Measurement::SelectedOutput,
                &trusted_keys,
                &fixture.fs(),
            )
            .expect_err(&format!("malformed npkg case '{label}' must fail closed even when pinned+signed"))
        );
        assert!(err.contains(expected_err), "case {label}: expected '{expected_err}', got '{err}'");
    }
}

#[test]
fn mantle_v2_npkg_v3_rejects_elf64_pf_x_split_brain_and_wx_violations() {
    let valid = super::pkgbuild::build_valid_npkg_v3(b"split-brain-check", 2);
    super::super::crown::validate_npkg_v3_bytes(&valid).expect("valid bound container passes");

    let payload_off = read_le_usize(&valid, 176, "payload_off");
    let payload_len = read_le_usize(&valid, 184, "payload_len");
    let slice0_rel = read_le_usize(&valid, payload_off + 16 + 8, "s0 off");
    let slice0_len = read_le_usize(&valid, payload_off + 16 + 16, "s0 len");
    let slice0_abs = payload_off + slice0_rel;

    let reseal_slice0 = |buf: &mut [u8]| {
        let new_slice0_b3 = blake3::hash(&buf[slice0_abs..slice0_abs + slice0_len]);
        buf[payload_off + 16 + 32..payload_off + 16 + 64].copy_from_slice(new_slice0_b3.as_bytes());
        let new_payload_b3 = blake3::hash(&buf[payload_off..payload_off + payload_len]);
        buf[112..144].copy_from_slice(new_payload_b3.as_bytes());
        buf[320..352].copy_from_slice(new_payload_b3.as_bytes());
        super::pkgbuild::reseal_npkg_v3_headers(buf);
    };

    let mut split_brain = valid.clone();
    split_brain[slice0_abs + 4096] ^= 0xff;
    reseal_slice0(&mut split_brain);
    let err = format!(
        "{:?}",
        super::super::crown::validate_npkg_v3_bytes(&split_brain).expect_err("split-brain must fail")
    );
    assert!(err.contains("split-brain"), "expected split-brain diagnostic, got: {err}");

    let mut wx_violation = valid.clone();
    let p_flags_off = slice0_abs + 64 + 4;
    wx_violation[p_flags_off..p_flags_off + 4].copy_from_slice(&(1u32 | 2u32 | 4u32).to_le_bytes());
    reseal_slice0(&mut wx_violation);
    let wx_err =
        format!("{:?}", super::super::crown::validate_npkg_v3_bytes(&wx_violation).expect_err("W^X must fail"));
    assert!(wx_err.contains("W^X"), "expected W^X diagnostic, got: {wx_err}");

    let mut zero_artifact = valid;
    zero_artifact[112..144].fill(0u8);
    super::pkgbuild::reseal_npkg_v3_headers(&mut zero_artifact);
    let zero_err = format!(
        "{:?}",
        super::super::crown::validate_npkg_v3_bytes(&zero_artifact).expect_err("all-zero artifact_blake3 must fail")
    );
    assert!(
        zero_err.contains("artifact_blake3"),
        "expected artifact_blake3 mismatch diagnostic, got: {zero_err}"
    );
}
