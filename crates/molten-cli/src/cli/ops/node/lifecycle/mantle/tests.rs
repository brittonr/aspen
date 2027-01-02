#[derive(clap::Parser)]
struct Harness {
    #[command(subcommand)]
    command: super::super::super::command::Top,
}

fn fixed_mantle_test_signing_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[0x42_u8; 32])
}

fn fixed_mantle_pinned_root_set() -> molten::delegation::noble_admit::PinnedTrustRootSet {
    static PINNED_OPERATOR_PK: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    let pinned_pk = PINNED_OPERATOR_PK.get_or_init(|| fixed_mantle_test_signing_key().verifying_key().to_bytes());
    let pinned_root =
        molten::delegation::noble_admit::PinnedTrustRoot::from_compiled_anchor("cli-mantle-test-operator", pinned_pk)
            .expect("compiled anchor");
    molten::delegation::noble_admit::PinnedTrustRootSet::from_pinned_roots(vec![pinned_root]).expect("pinned set")
}

struct SealFixture {
    workspace: crate::test_support::ProcessWorkspace,
    bin_path: std::path::PathBuf,
    bin_bytes: &'static [u8],
    ca_dir: std::path::PathBuf,
    pins_bytes: Vec<u8>,
}

impl SealFixture {
    fn new(label: &str) -> Self {
        let workspace = crate::test_support::process_workspace(label).expect("isolated workspace");
        let bin_path = workspace.join("molten-bin");
        let bin_bytes = b"\x7fELF\x02\x01\x01\x00mantle-cli-test-binary";
        std::fs::write(&bin_path, bin_bytes).expect("write test binary");
        let ca_dir = workspace.join("noble-fleet-tcb");
        let pins_bytes = super::fixture::write_pins(&ca_dir);
        Self {
            workspace,
            bin_path,
            bin_bytes,
            ca_dir,
            pins_bytes,
        }
    }

    fn seal_args(&self, spec: SealArgsSpec<'_>) -> super::super::super::command::base::SealMantleTrust {
        super::super::super::command::base::SealMantleTrust {
            host: spec.host.to_owned(),
            molten_bin: Some(self.bin_path.clone()),
            fleet_tcb_ca_dir: self.ca_dir.clone(),
            signing_key_file: spec.signing_key_file,
            generate_key: false,
            out: spec.out,
        }
    }
}

struct SealArgsSpec<'a> {
    host: &'a str,
    signing_key_file: std::path::PathBuf,
    out: std::path::PathBuf,
}

fn assert_generate_key_and_v2_seal(fx: &SealFixture) -> (std::path::PathBuf, Vec<u8>, Vec<u8>) {
    use std::os::unix::fs::PermissionsExt;

    let key_path = fx.workspace.join("keys/mantle.key");
    let out_path = fx.workspace.join("state/source-gate-trust.v2.preserves");
    let missing_err = super::seal_mantle_trust(fx.seal_args(SealArgsSpec {
        host: "britton-mac-pro",
        signing_key_file: key_path.clone(),
        out: out_path.clone(),
    }))
    .expect_err("missing key without --generate-key fails closed");
    assert!(format!("{missing_err:?}").contains("--generate-key"));
    assert!(!out_path.exists());

    let parsed = <Harness as clap::Parser>::try_parse_from([
        "node",
        "seal-mantle-trust",
        "--host",
        "britton-mac-pro",
        "--molten-bin",
        fx.bin_path.to_str().expect("utf8 bin"),
        "--fleet-tcb-ca-dir",
        fx.ca_dir.to_str().expect("utf8 ca dir"),
        "--signing-key-file",
        key_path.to_str().expect("utf8 key"),
        "--generate-key",
        "--out",
        out_path.to_str().expect("utf8 out"),
    ])
    .expect("clap parses seal-mantle-trust");
    let super::super::super::command::Top::SealMantleTrust(args) = parsed.command else {
        panic!("expected SealMantleTrust subcommand");
    };
    super::seal_mantle_trust(args).expect("seal-mantle-trust succeeds with --generate-key");

    let key_meta = std::fs::metadata(&key_path).expect("generated key metadata");
    assert_eq!(key_meta.permissions().mode() & 0o777, 0o600, "generated key must be 0600");
    let seed_bytes = std::fs::read(&key_path).expect("read generated key");
    assert_eq!(seed_bytes.len(), 32, "generated key must be 32 raw bytes");

    let sealed_bytes = std::fs::read(&out_path).expect("read sealed v2 trust envelope");
    let sealed_env = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical_for_schema(
        &sealed_bytes,
        molten_preserves_core::kamacite_v2::EnvelopeScope {
            schema_id: molten::delegation::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_SCHEMA,
            domain_tag: molten::delegation::noble_admit::SOURCE_GATE_TRUST_ENVELOPE_DOMAIN,
        },
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )
    .expect("sealed output must be canonical kamacite-preserves-packed-canonical-v2 vein_envelope");
    assert_eq!(sealed_env.format(), molten_preserves_core::kamacite_v2::KAMACITE_PRESERVES_FORMAT_V2);
    (out_path, seed_bytes, sealed_bytes)
}

fn assert_pinned_verify_legacy_denial_and_summary(
    fx: &SealFixture,
    self_signed_path: &std::path::Path,
    pinned_set: &molten::delegation::noble_admit::PinnedTrustRootSet,
) -> std::path::PathBuf {
    let fixed_seed = [0x42_u8; 32];
    let fixed_key_path = fx.workspace.join("keys/fixed.key");
    std::fs::write(&fixed_key_path, fixed_seed).expect("write fixed seed");
    let fixed_signing = fixed_mantle_test_signing_key();
    let out_fixed = fx.workspace.join("state/source-gate-trust-fixed.v2.preserves");
    super::seal_mantle_trust(fx.seal_args(SealArgsSpec {
        host: "britton-mac-pro",
        signing_key_file: fixed_key_path.clone(),
        out: out_fixed.clone(),
    }))
    .expect("seal with fixed operator key");

    let strict = super::MantleTrustVerifyMode::StrictVerify;
    let legacy = super::MantleTrustVerifyMode::LegacyAuditReadonly;
    let admitted = super::verify_mantle_trust_file_with_roots(&out_fixed, pinned_set, strict)
        .expect("v2 envelope verifies strictly against PinnedTrustRootSet");
    assert_eq!(admitted.claims.host, "britton-mac-pro");
    assert_eq!(admitted.claims.molten_bin_blake3.as_hex(), blake3::hash(fx.bin_bytes).to_hex().as_str());
    assert_eq!(admitted.claims.fleet_tcb_pins_blake3.as_hex(), blake3::hash(&fx.pins_bytes).to_hex().as_str());
    assert_eq!(admitted.signature_scheme, molten::delegation::noble_admit::SignatureScheme::Ed25519Strict);
    assert!(admitted.non_claims.is_asymmetric_signature_verified);
    assert!(!admitted.non_claims.is_legacy_json_fallback_used);
    assert!(super::verify_mantle_trust_file_with_roots(self_signed_path, pinned_set, strict).is_err());

    let legacy_path = fx.workspace.join("state/legacy-source-gate-trust.json");
    let legacy_json = br#"{"schema":"molten-node-source-trust-v2-mantle","host":"britton-mac-pro"}"#;
    std::fs::write(&legacy_path, legacy_json).expect("write legacy json");
    assert!(super::verify_mantle_trust_file_with_roots(&legacy_path, pinned_set, strict).is_err());
    let audit_err = super::verify_mantle_trust_file_with_roots(&legacy_path, pinned_set, legacy)
        .expect_err("--legacy-audit must never admit");
    assert!(audit_err.to_string().contains("is_admitted=false"));
    let diag = super::audit_legacy_mantle_trust_readonly(legacy_json);
    assert!(!diag.is_admitted);
    assert!(diag.is_utf8_json_object);

    let validated =
        molten::daemon_core::seal_mantle_trust_paths("britton-mac-pro", &fx.bin_path, &fx.ca_dir, &fixed_signing)
            .expect("validated trust");
    let fixed_env = molten_preserves_core::kamacite_v2::VeinEnvelope::decode_canonical(
        &std::fs::read(&out_fixed).expect("read fixed"),
        &molten_preserves_core::kamacite_v2::VeinEnvelope::default_limits(),
    )
    .expect("decode fixed");
    let summary = super::format_public_summary(&validated, &fixed_env, &out_fixed, &out_fixed);
    assert!(summary.contains("kamacite-preserves-packed-canonical-v2"));
    assert!(summary.contains(&validated.host));
    assert!(summary.contains(&validated.molten_bin_blake3));
    assert!(summary.contains(&validated.fleet_tcb_pins_blake3));
    assert!(!summary.contains(&hex::encode(fixed_seed)), "summary must never print secret key bytes");

    let bad_ext = fx.workspace.join("state/source-gate-trust.txt");
    assert!(
        super::seal_mantle_trust(fx.seal_args(SealArgsSpec {
            host: "britton-mac-pro",
            signing_key_file: fixed_key_path.clone(),
            out: bad_ext.clone(),
        }))
        .is_err()
    );
    assert!(!bad_ext.exists());
    fixed_key_path
}

fn assert_daemon_json_and_prev_gen_companions(
    fx: &SealFixture,
    fixed_key_path: &std::path::Path,
    pinned_set: &molten::delegation::noble_admit::PinnedTrustRootSet,
) {
    let fixed_signing = fixed_mantle_test_signing_key();
    let daemon_state = fx.workspace.join("daemon-state");
    let json_out = daemon_state.join(molten::daemon_core::SOURCE_GATE_TRUST_FILE);
    let (bin_gen_a, bin_gen_b) = (fx.workspace.join("molten-gen-a"), fx.workspace.join("molten-gen-b"));
    let (gen_a_bytes, gen_b_bytes) =
        (b"\x7fELF\x02\x01\x01\x00mantle-daemon-gen-a", b"\x7fELF\x02\x01\x01\x00mantle-daemon-gen-b");
    std::fs::write(&bin_gen_a, gen_a_bytes).expect("write gen a");
    std::fs::write(&bin_gen_b, gen_b_bytes).expect("write gen b");
    let (hash_a, hash_b) = (blake3::hash(gen_a_bytes), blake3::hash(gen_b_bytes));
    for (bin, label) in [(bin_gen_a, "seal gen A"), (bin_gen_b, "seal gen B")] {
        let mut args = fx.seal_args(SealArgsSpec {
            host: "aspen1",
            signing_key_file: fixed_key_path.to_path_buf(),
            out: json_out.clone(),
        });
        args.molten_bin = Some(bin);
        super::seal_mantle_trust(args).expect(label);
    }

    let primary_json: molten::daemon_core::MantleTrust =
        serde_json::from_slice(&std::fs::read(&json_out).expect("read primary json")).expect("parse primary json");
    assert_eq!(primary_json.schema, molten::daemon_core::MANTLE_TRUST_SCHEMA);
    assert_eq!(primary_json.molten_bin_blake3, hash_b.to_hex().as_str());
    for (expected_hash, label) in [(hash_a, "gen-a"), (hash_b, "gen-b")] {
        let companion_json_path =
            daemon_state.join(molten::daemon_core::generation_keyed_trust_filename(expected_hash));
        let companion: molten::daemon_core::MantleTrust =
            serde_json::from_slice(&std::fs::read(&companion_json_path).expect("read companion json"))
                .expect("parse companion json");
        assert_eq!(companion.schema, molten::daemon_core::MANTLE_TRUST_SCHEMA, "{label}");
        assert_eq!(companion.molten_bin_blake3, expected_hash.to_hex().as_str(), "{label}");
        let msg = molten::daemon_core::canonical_signing_message(molten::daemon_core::SigningMessageInput {
            host: &companion.host,
            molten_bin_path: &companion.molten_bin_path,
            molten_bin_blake3: &companion.molten_bin_blake3,
            fleet_tcb_ca_dir: &companion.fleet_tcb_ca_dir,
            fleet_tcb_pins_blake3: &companion.fleet_tcb_pins_blake3,
        });
        let sig_bytes: [u8; 64] =
            hex::decode(&companion.signature_hex).expect("sig hex").try_into().expect("64-byte sig");
        let sig = ed25519_dalek::Signature::from_bytes(&sig_bytes);
        fixed_signing
            .verifying_key()
            .verify_strict(msg.as_bytes(), &sig)
            .expect("companion JSON sig verifies");

        let companion_v2_path =
            daemon_state.join(format!("source-gate-trust.{}.v2.preserves", &expected_hash.to_hex().as_str()[..16]));
        let strict = super::MantleTrustVerifyMode::StrictVerify;
        let admitted_v2 = super::verify_mantle_trust_file_with_roots(&companion_v2_path, pinned_set, strict)
            .expect("companion v2 verifies");
        assert_eq!(admitted_v2.claims.molten_bin_blake3.as_hex(), expected_hash.to_hex().as_str(), "{label}");
    }
    let sibling_v2 = daemon_state.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE);
    let admitted_primary_v2 =
        super::verify_mantle_trust_file_with_roots(&sibling_v2, pinned_set, super::MantleTrustVerifyMode::StrictVerify)
            .expect("sibling v2 verifies");
    assert_eq!(admitted_primary_v2.claims.molten_bin_blake3.as_hex(), hash_b.to_hex().as_str());

    let daemon_root = molten::node_state::DirectoryRoot::open_existing(&daemon_state).expect("open daemon state");
    let Err(daemon_err) = molten::daemon_core::verify_selected_node_output_with_root(&daemon_root) else {
        panic!("temp workspace path must fail /nix/store check after mantle JSON parse succeeds");
    };
    let daemon_err_text = format!("{daemon_err:#}");
    assert!(["/nix/store", "molten_bin_path"].iter().any(|needle| daemon_err_text.contains(needle)));
    assert!(!daemon_err_text.contains("source trust selection"));
    assert!(!daemon_err_text.contains("parse failed"));
}

#[test]
fn seal_mantle_trust_generates_0600_key_seals_v2_envelope_verifies_against_pinned_root_and_denies_self_signed() {
    let fx = SealFixture::new("cli-seal-mantle-trust");
    let pinned_set = fixed_mantle_pinned_root_set();
    let (out_path, seed_bytes, sealed_bytes) = assert_generate_key_and_v2_seal(&fx);
    let fixed_key_path = assert_pinned_verify_legacy_denial_and_summary(&fx, &out_path, &pinned_set);
    assert_daemon_json_and_prev_gen_companions(&fx, &fixed_key_path, &pinned_set);

    let hex_key_path = fx.workspace.join("keys/mantle.hex");
    std::fs::write(&hex_key_path, format!("{}\n", hex::encode(&seed_bytes))).expect("write hex key");
    let out_path_hex = fx.workspace.join("state/source-gate-trust-hex.v2.preserves");
    super::seal_mantle_trust(fx.seal_args(SealArgsSpec {
        host: "britton-mac-pro",
        signing_key_file: hex_key_path,
        out: out_path_hex.clone(),
    }))
    .expect("seal-mantle-trust accepts 64-hex key");
    assert_eq!(std::fs::read(&out_path_hex).expect("read hex-sealed trust"), sealed_bytes);

    let out_self = fx.workspace.join("state/source-gate-trust-self.v2.preserves");
    let mut self_args = fx.seal_args(SealArgsSpec {
        host: "aspen2",
        signing_key_file: fixed_key_path,
        out: out_self.clone(),
    });
    self_args.molten_bin = None;
    super::seal_mantle_trust(self_args).expect("seal-mantle-trust defaults --molten-bin to /proc/self/exe");
    let admitted_self =
        super::verify_mantle_trust_file_with_roots(&out_self, &pinned_set, super::MantleTrustVerifyMode::StrictVerify)
            .expect("verify self-exe v2 envelope");
    let expected_self_path = std::fs::canonicalize("/proc/self/exe").expect("canonical /proc/self/exe");
    assert_eq!(admitted_self.claims.molten_bin_path, expected_self_path.to_str().expect("utf8 self exe"));
    assert_eq!(
        admitted_self.claims.molten_bin_blake3.as_hex(),
        blake3::hash(&std::fs::read(&expected_self_path).expect("read self exe")).to_hex().as_str()
    );
}
