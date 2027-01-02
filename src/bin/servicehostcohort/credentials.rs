#[derive(clap::Args)]
pub struct Arguments {
    #[arg(long)]
    pub cohort: std::path::PathBuf,
    #[arg(long)]
    pub source_trust: std::path::PathBuf,
    #[arg(long)]
    pub signed_output: std::path::PathBuf,
    #[arg(long)]
    pub issuer_key: std::path::PathBuf,
    #[arg(long)]
    pub holder_key: std::path::PathBuf,
    #[arg(long)]
    pub policy: std::path::PathBuf,
    #[arg(long)]
    pub request: std::path::PathBuf,
    #[arg(long)]
    pub nonce_file: std::path::PathBuf,
    #[arg(long, value_enum, default_value = "text")]
    pub request_format: Format,
    /// Explicit external qualification only: export public trust revoking this actual signed token.
    /// Does not change current host trust or retain private seeds.
    #[arg(long)]
    pub revoked_trust_output: Option<String>,
}

#[derive(Clone, clap::ValueEnum)]
#[octet::sealed_enum]
pub enum Format {
    Text,
    Packed,
}

pub(super) fn authorize(args: Arguments) -> molten::failures::Result<()> {
    let root = molten::node_state::DirectoryRoot::open_existing(&args.cohort)?;
    let trust_bytes = super::source::read_input(&args.source_trust, 16_384)?;
    if root.read(&molten::node_state::RelativePath::parse("source-gate-trust.json")?, 16_384)? != trust_bytes {
        return Err(super::invalid("explicit independent source selection differs from authored cohort"));
    }
    let trust: serde_json::Value =
        serde_json::from_slice(&trust_bytes).map_err(|_| super::invalid("invalid source trust JSON"))?;
    if trust.get("output").and_then(serde_json::Value::as_str) != args.signed_output.to_str() {
        return Err(super::invalid("explicit signed output differs from independently selected cohort"));
    }
    let validation = molten::daemon_core::verify_selected_node_output_with_root(&root)?;
    let bytes = root.read(&molten::node_state::RelativePath::parse("admission.preserves")?, 16_777_216)?;
    let bundle_ref = molten::codec::content_ref_from_bytes(&bytes);
    let bundle = molten::node_service_host::codec::decode(&bytes, &bundle_ref)?;
    if bundle
        .services
        .iter()
        .chain(bundle.replacements.iter().map(|replacement| &replacement.service))
        .any(|service| service.executable.source_gate_ref != validation.expected_startup_validation_ref)
    {
        return Err(super::invalid("cohort source admission differs from actual verified selected output"));
    }
    debug_assert!(!bundle_ref.is_empty());
    let mut operator = super::operator::Authority::open(&args.issuer_key, &args.holder_key, &args.policy, &root)?;
    operator.bind_existing_trust(&root)?;
    let request = request(&args.request, args.request_format)?;
    let nonce: [u8; 32] = super::source::read_input(&args.nonce_file, 32)?
        .as_slice()
        .try_into()
        .map_err(|_| super::invalid("invocation nonce must contain exactly 32 raw bytes"))?;
    operator.authorize(&root, &bundle_ref, &request, nonce)?;
    let reference = molten::node_service_host::authority::request_ref(&bundle_ref, &request)?;
    debug_assert!(!reference.is_empty());
    if let Some(output) = args.revoked_trust_output {
        let path = molten::node_state::RelativePath::parse(&output)?;
        if output == "service-host-trust" {
            return Err(super::invalid("revocation fixture cannot replace host trust"));
        }
        let credential = molten::node_service_host::authority::wire::decode_credential(
            &root.read(&molten::node_service_host::authority::credential_path(&reference)?, 2_228_224)?,
        )?;
        let token = basalt::ucan::CompactToken::new(&credential.token)
            .map_err(|_| super::invalid("actual signed qualification token cannot be decoded"))?;
        let mut trust = molten::node_service_host::authority::wire::decode_trust(
            &root.read(&molten::node_state::RelativePath::parse("service-host-trust")?, 262_144)?,
        )?;
        let proof: [u8; 32] = basalt::ucan::proof_reference(&token)
            .as_bytes()
            .try_into()
            .map_err(|_| super::invalid("actual UCAN proof digest has unexpected width"))?;
        if !trust.revoked.contains(&proof) {
            trust.revoked.push(proof);
        }
        root.write_new(&path, &molten::node_service_host::authority::wire::encode_trust(&trust)?)?;
    }
    println!(
        "{}",
        molten::codec::to_text(&molten::codec::record("experimental-exact-invocation-authored-v1", vec![
            molten::codec::string(&bundle_ref),
            molten::codec::string(reference),
            molten::codec::string("signature-is-not-execution-evidence"),
        ]))?
    );
    Ok(())
}

fn request(
    path: &std::path::Path,
    format: Format,
) -> molten::failures::Result<molten::node_service_hosting::OperationRequest> {
    let bytes = super::source::read_input(path, 65_536)?;
    let value = match format {
        Format::Packed => molten::codec::strict_canonical_decode(&bytes)?.value,
        Format::Text => molten::codec::parse_text(
            std::str::from_utf8(&bytes).map_err(|_| super::invalid("preview request text is not UTF-8"))?,
        )?,
    };
    let fields = molten::codec::simple_record_fields(&value, "node-service-host-operation-request-v1", 5)?;
    let number = fields[2]
        .as_u64()
        .ok_or_else(|| super::invalid("logical tick must be u64"))?
        .map_err(|_| super::invalid("logical tick is out of range"))?;
    let operation = molten::codec::required_string_field(&fields[0], "operation")?;
    let subject = molten::codec::required_string_field(&fields[1], "subject")?;
    debug_assert!(!operation.is_empty());
    debug_assert!(!subject.is_empty());
    Ok(molten::node_service_hosting::OperationRequest {
        operation,
        subject,
        logical_tick: number,
        state_ref: molten::codec::required_content_ref_string(&fields[3], "state ref")?,
        input_ref: molten::codec::required_content_ref_string(&fields[4], "input ref")?,
    })
}
