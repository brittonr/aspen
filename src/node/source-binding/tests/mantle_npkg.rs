use super::super as binding;
use super::MantleFixture;
use super::NIX_BIN_PATH;
use super::NIX_CA_DIR;
use super::build_valid_npkg_v3;
use super::reseal_npkg_v3_headers;
use super::seal_nld1_internal_digest;

#[test]
fn mantle_v2_rejects_spoofed_18_byte_and_malformed_576_byte_npkg_v3_containers() {
    let valid_base = build_valid_npkg_v3(b"base-valid-npkg", 2);
    let table_offset = u64::from_le_bytes(valid_base[512..520].try_into().expect("offset")) as usize;
    let first_nld1_rel =
        u64::from_le_bytes(valid_base[table_offset + 16 + 160..table_offset + 16 + 168].try_into().expect("nld1 off"))
            as usize;
    let first_nld1_abs = table_offset + first_nld1_rel;
    let first_nld1_len =
        u64::from_le_bytes(valid_base[table_offset + 16 + 168..table_offset + 16 + 176].try_into().expect("nld1 len"))
            as usize;

    let mut cases: Vec<(&str, Vec<u8>, &str)> = Vec::new();

    // 1. Substring-spoofed 18-byte fake container MUST be rejected.
    cases.push((
        "spoofed-18-byte-fake",
        b"NPKG\x03\x00\x00\x00NPTB\x01\x00\x00\x00NLD1\x01\x02\x03\x04".to_vec(),
        "below required 576-byte header",
    ));

    // 2. Padded 600-byte raw substring-spoofed container without valid hashes MUST be rejected.
    let mut padded_fake = vec![0u8; 600];
    padded_fake[0..8].copy_from_slice(binding::mantle::NPKG_V3_MAGIC);
    padded_fake[8..12].copy_from_slice(&binding::mantle::NPKG_VERSION_V3.to_le_bytes());
    padded_fake[12..16].copy_from_slice(&binding::mantle::NPKG_FLAG_HAS_PROOF_TABLE.to_le_bytes());
    padded_fake[240..248].copy_from_slice(&600u64.to_le_bytes());
    padded_fake[576..584].copy_from_slice(binding::mantle::NPTB_V1_MAGIC);
    padded_fake[584..588].copy_from_slice(binding::mantle::NLD1_MAGIC);
    padded_fake[588..592].copy_from_slice(&[1, 2, 3, 4]);
    cases.push(("padded-substring-fake", padded_fake, "ext_hdr_blake3 digest mismatch"));

    // 3. Wrong magic.
    let mut bad_magic = valid_base.clone();
    bad_magic[0..8].copy_from_slice(b"NPKG\x02\x00\x00\x00");
    reseal_npkg_v3_headers(&mut bad_magic);
    cases.push(("wrong-magic", bad_magic, "header magic"));

    // 4. Wrong version (2 instead of 3).
    let mut bad_version = valid_base.clone();
    bad_version[8..12].copy_from_slice(&2u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_version);
    cases.push(("wrong-version", bad_version, "unsupported npkg bundle version"));

    // 5. Missing NPKG_FLAG_HAS_PROOF_TABLE (1 << 6) in base header flags.
    let mut missing_flag = valid_base.clone();
    missing_flag[12..16].copy_from_slice(&0u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut missing_flag);
    cases.push(("missing-proof-table-flag", missing_flag, "NPKG_FLAG_HAS_PROOF_TABLE"));

    // 6. Non-zero base header reserved [248..256].
    let mut bad_base_reserved = valid_base.clone();
    bad_base_reserved[248..256].copy_from_slice(&1u64.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_base_reserved);
    cases.push(("bad-base-reserved", bad_base_reserved, "reserved field [248..256]"));

    // 7. Unprefixed ext_hdr_blake3 (missing `noble-npkg-v3-ext-hdr/v1\0` domain separation).
    let mut unprefixed_ext_hash = valid_base.clone();
    let raw_ext_hash = blake3::hash(&unprefixed_ext_hash[512..576]);
    unprefixed_ext_hash[448..480].copy_from_slice(raw_ext_hash.as_bytes());
    let hdr_hash = blake3::hash(&unprefixed_ext_hash[0..480]);
    unprefixed_ext_hash[480..512].copy_from_slice(hdr_hash.as_bytes());
    cases.push(("unprefixed-ext-hdr-blake3", unprefixed_ext_hash, "ext_hdr_blake3 digest mismatch"));

    // 8. Mismatched total_file_len.
    let mut bad_len = valid_base.clone();
    bad_len[240..248].copy_from_slice(&((valid_base.len() as u64) + 8).to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_len);
    cases.push(("bad-total-file-len", bad_len, "total_file_len mismatch"));

    // 9. Tampered header_blake3.
    let mut bad_hdr_hash = valid_base.clone();
    bad_hdr_hash[480] ^= 0x01;
    cases.push(("bad-header-blake3", bad_hdr_hash, "header_blake3 digest mismatch"));

    // 10. Zero proof_entry_count.
    let mut zero_entries = valid_base.clone();
    zero_entries[528..532].copy_from_slice(&0u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut zero_entries);
    cases.push(("zero-proof-entries", zero_entries, "proof_entry_count"));

    // 11. Wrong extended header verification_depth.
    let mut bad_depth = valid_base.clone();
    bad_depth[536..540].copy_from_slice(&2u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_depth);
    cases.push(("bad-verification-depth", bad_depth, "verification_depth"));

    // 12. Non-zero ext_reserved.
    let mut bad_ext_reserved = valid_base.clone();
    bad_ext_reserved[540..544].copy_from_slice(&1u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_ext_reserved);
    cases.push(("bad-ext-reserved", bad_ext_reserved, "ext_reserved"));

    // 13. Tampered proof_table_blake3 (with domain-separated ext_hdr_blake3 resealed).
    let mut bad_table_hash = valid_base.clone();
    bad_table_hash[544] ^= 0x01;
    let mut ext_hasher = blake3::Hasher::new();
    ext_hasher.update(binding::mantle::NPKG_V3_EXT_HDR_DOMAIN);
    ext_hasher.update(&bad_table_hash[512..576]);
    bad_table_hash[448..480].copy_from_slice(ext_hasher.finalize().as_bytes());
    let hdr_hash = blake3::hash(&bad_table_hash[0..480]);
    bad_table_hash[480..512].copy_from_slice(hdr_hash.as_bytes());
    cases.push(("bad-proof-table-blake3", bad_table_hash, "proof_table_blake3 digest mismatch"));

    // 14. Wrong NPTB magic.
    let mut bad_nptb_magic = valid_base.clone();
    bad_nptb_magic[table_offset..table_offset + 8].copy_from_slice(b"NPTB\x02\x00\x00\x00");
    reseal_npkg_v3_headers(&mut bad_nptb_magic);
    cases.push(("bad-nptb-magic", bad_nptb_magic, "NPTB proof table missing"));

    // 15. Wrong entry verification_depth (`entry[184..188] != 3`).
    let mut bad_entry_depth = valid_base.clone();
    bad_entry_depth[table_offset + 16 + 184..table_offset + 16 + 188].copy_from_slice(&2u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_entry_depth);
    cases.push(("bad-entry-depth", bad_entry_depth, "entry verification_depth"));

    // 16. Non-zero entry_reserved (`entry[188..192] != 0`).
    let mut bad_entry_reserved = valid_base.clone();
    bad_entry_reserved[table_offset + 16 + 188..table_offset + 16 + 192].copy_from_slice(&1u32.to_le_bytes());
    reseal_npkg_v3_headers(&mut bad_entry_reserved);
    cases.push(("bad-entry-reserved", bad_entry_reserved, "entry_reserved"));

    // 17. Overlapping NLD1 entries inside proof_table_slice (entry 1 points to entry 0's blob).
    let mut overlapping_nld1 = valid_base.clone();
    let entry0 = overlapping_nld1[table_offset + 16..table_offset + 16 + 256].to_vec();
    overlapping_nld1[table_offset + 16 + 256..table_offset + 16 + 512].copy_from_slice(&entry0);
    reseal_npkg_v3_headers(&mut overlapping_nld1);
    cases.push(("overlapping-nld1", overlapping_nld1, "overlapping NLD1"));

    // 18. Non-zero NLD1 flags.
    let mut bad_nld1_flags = valid_base.clone();
    bad_nld1_flags[first_nld1_abs + 6..first_nld1_abs + 8].copy_from_slice(&1u16.to_le_bytes());
    seal_nld1_internal_digest(&mut bad_nld1_flags[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    let new_proof_hash = blake3::hash(&bad_nld1_flags[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    bad_nld1_flags[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(new_proof_hash.as_bytes());
    reseal_npkg_v3_headers(&mut bad_nld1_flags);
    cases.push(("bad-nld1-flags", bad_nld1_flags, "NLD1 flags must be 0"));

    // 19. Zero delta_decl_count in NLD1.
    let mut zero_delta_decls = valid_base.clone();
    zero_delta_decls[first_nld1_abs + 44..first_nld1_abs + 48].copy_from_slice(&0u32.to_le_bytes());
    seal_nld1_internal_digest(&mut zero_delta_decls[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    let zero_decl_hash = blake3::hash(&zero_delta_decls[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    zero_delta_decls[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(zero_decl_hash.as_bytes());
    reseal_npkg_v3_headers(&mut zero_delta_decls);
    cases.push(("zero-delta-decls", zero_delta_decls, "zero delta declarations"));

    // 20. All-zero NLD1 payload after 96-byte header.
    let mut all_zero_nld1 = valid_base.clone();
    all_zero_nld1[first_nld1_abs + binding::mantle::NLD1_HEADER_SIZE..first_nld1_abs + first_nld1_len].fill(0);
    seal_nld1_internal_digest(&mut all_zero_nld1[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    let zero_proof_hash = blake3::hash(&all_zero_nld1[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    all_zero_nld1[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(zero_proof_hash.as_bytes());
    reseal_npkg_v3_headers(&mut all_zero_nld1);
    cases.push(("all-zero-nld1-payload", all_zero_nld1, "all-zero"));

    // 21. Tampered NLD1 internal payload digest (`nld1[64..96]`) with entry `nld1_b3` resealed.
    let mut bad_nld1_internal = valid_base.clone();
    bad_nld1_internal[first_nld1_abs + 64] ^= 0x01;
    let resealed_entry_b3 = blake3::hash(&bad_nld1_internal[first_nld1_abs..first_nld1_abs + first_nld1_len]);
    bad_nld1_internal[table_offset + 16 + 128..table_offset + 16 + 160].copy_from_slice(resealed_entry_b3.as_bytes());
    reseal_npkg_v3_headers(&mut bad_nld1_internal);
    cases.push(("bad-nld1-internal-digest", bad_nld1_internal, "NLD1 internal payload BLAKE3 header digest mismatch"));

    // 22. Tampered entry `nld1_b3` (`entry[128..160]`) mismatch.
    let mut bad_nld1_hash = valid_base.clone();
    bad_nld1_hash[table_offset + 16 + 128] ^= 0x01;
    reseal_npkg_v3_headers(&mut bad_nld1_hash);
    cases.push(("bad-nld1-proof-blake3", bad_nld1_hash, "proof_blake3 digest mismatch"));

    for (label, bad_npkg, expected_err) in cases {
        let fixture = MantleFixture::new(&format!("mantle-v2-npkg-{label}"), NIX_BIN_PATH, NIX_CA_DIR);
        std::fs::write(fixture.ca_dir.join("bad.npkg"), &bad_npkg).expect("write bad npkg");
        let pins = serde_json::json!({
            "schema": binding::mantle::FLEET_TCB_PINS_SCHEMA,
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
            binding::mantle::admit_measured_with_fs(
                &trust_bytes,
                binding::Measurement::SelectedOutput,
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
    let valid = build_valid_npkg_v3(b"split-brain-check", 2);
    binding::mantle::validate_npkg_v3_bytes(&valid).expect("valid bound container passes");

    let payload_off = u64::from_le_bytes(valid[176..184].try_into().expect("payload_off")) as usize;
    let payload_len = u64::from_le_bytes(valid[184..192].try_into().expect("payload_len")) as usize;
    let slice0_rel =
        u64::from_le_bytes(valid[payload_off + 16 + 8..payload_off + 16 + 16].try_into().expect("s0 off")) as usize;
    let slice0_len =
        u64::from_le_bytes(valid[payload_off + 16 + 16..payload_off + 16 + 24].try_into().expect("s0 len")) as usize;
    let slice0_abs = payload_off + slice0_rel;

    // 1. Split-brain attack: mutate ELF64 PF_X code byte inside NFAT slice 0, then faithfully recompute
    //    slice BLAKE3, payload BLAKE3, artifact BLAKE3, and header BLAKE3 so EVERY hash matches —
    //    leaving ONLY `ELF64 PF_X != exec_text`. MUST fail closed!
    let mut split_brain = valid.clone();
    // ELF64 PF_X starts at p_offset = 4096 inside slice 0.
    split_brain[slice0_abs + 4096] ^= 0xff;
    let new_slice0_b3 = blake3::hash(&split_brain[slice0_abs..slice0_abs + slice0_len]);
    split_brain[payload_off + 16 + 32..payload_off + 16 + 64].copy_from_slice(new_slice0_b3.as_bytes());
    let new_payload_b3 = blake3::hash(&split_brain[payload_off..payload_off + payload_len]);
    split_brain[112..144].copy_from_slice(new_payload_b3.as_bytes());
    split_brain[320..352].copy_from_slice(new_payload_b3.as_bytes());
    reseal_npkg_v3_headers(&mut split_brain);
    let err =
        format!("{:?}", binding::mantle::validate_npkg_v3_bytes(&split_brain).expect_err("split-brain must fail"));
    assert!(err.contains("split-brain"), "expected split-brain diagnostic, got: {err}");

    // 2. W^X violation: mark PT_LOAD(PF_X) as also writable (PF_W | PF_X) and reseal hashes.
    let mut wx_violation = valid.clone();
    let p_flags_off = slice0_abs + 64 + 4;
    wx_violation[p_flags_off..p_flags_off + 4].copy_from_slice(&(1u32 | 2u32 | 4u32).to_le_bytes());
    let new_slice0_b3 = blake3::hash(&wx_violation[slice0_abs..slice0_abs + slice0_len]);
    wx_violation[payload_off + 16 + 32..payload_off + 16 + 64].copy_from_slice(new_slice0_b3.as_bytes());
    let new_payload_b3 = blake3::hash(&wx_violation[payload_off..payload_off + payload_len]);
    wx_violation[112..144].copy_from_slice(new_payload_b3.as_bytes());
    wx_violation[320..352].copy_from_slice(new_payload_b3.as_bytes());
    reseal_npkg_v3_headers(&mut wx_violation);
    let wx_err = format!("{:?}", binding::mantle::validate_npkg_v3_bytes(&wx_violation).expect_err("W^X must fail"));
    assert!(wx_err.contains("W^X"), "expected W^X diagnostic, got: {wx_err}");

    // 3. Zeroed `artifact_blake3` bypass: zero bytes [112..144] and reseal extended header digests so
    //    all header/proof hashes still pass. MUST fail closed (no all-zero escape hatch).
    let mut zero_artifact = valid;
    zero_artifact[112..144].fill(0u8);
    reseal_npkg_v3_headers(&mut zero_artifact);
    let zero_err = format!(
        "{:?}",
        binding::mantle::validate_npkg_v3_bytes(&zero_artifact).expect_err("all-zero artifact_blake3 must fail")
    );
    assert!(
        zero_err.contains("artifact_blake3"),
        "expected artifact_blake3 mismatch diagnostic, got: {zero_err}"
    );
}
