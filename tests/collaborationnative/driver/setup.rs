//! Per-node operator authority, startup selection and exact host credentials.

pub const STARTUP: &str = "service-host-startup";

/// The admitted scope policy the operator authority publishes.
pub const SCOPE_POLICY: &str = r#"{"backends":{},"contracts":{"collaboration-scope":{"abilities":["resource/read","resource/use","resource/share","resource/bind","resource/move","scope/create","scope/membership"],"description":"Native collaboration operator","id":"collaboration-scope","resource_prefixes":["molten://collaboration/"]}},"schema_version":"ucan-nickel-contracts.policy.v1"}"#;

#[derive(Clone, Copy)]
pub struct NodePosition {
    pub index: u64,
    pub tick: u64,
}

/// Prepare one node root for `node serve`: operator trusts, startup selection and the exact
/// `load`/`install-effects` credentials the serving process will demand.
pub fn prepare(
    signed_main: &std::path::Path,
    node: &crate::producer::Node,
    issuer: &crate::authority::Issuer,
    position: NodePosition,
) -> crate::producer::Result<()> {
    let NodePosition { index, tick } = position;
    let window = crate::authority::Window::around_now()?;
    eprintln!("setup {index}: provision host");
    issuer.provision_host(&node.root, window)?;
    eprintln!("setup {index}: provision scope");
    issuer.provision_scope(&node.root, &crate::authority::scope::TrustInput {
        policies: &[SCOPE_POLICY],
        revoked_tokens: &[],
        logical_position: 0,
        unix_seconds: now()?,
    })?;
    eprintln!("setup {index}: startup");
    write_startup(node, tick)?;
    let activation_host = crate::driver::process::Host {
        signed_main,
        state_root: &node.path,
        issuer,
        index,
        control: None,
    };
    eprintln!("setup {index}: activation authorize");
    let operation =
        super::operations::wire::operation("install", vec![molten::codec::string(crate::producer::GROUP_ID)]);
    super::flow::authorize(&activation_host, node, &operation, 0)?;
    eprintln!("setup {index}: activation authorized");
    eprintln!("setup {index}: activation invoke");
    let (success, output) = super::process::invoke(&activation_host, "install", 0, None)?;
    eprintln!("setup {index}: activation done success={success}");
    if !success {
        return Err(format!("pre-serve group activation denied: {output}").into());
    }
    // The current-process validation reference is a fact of the executing binary, so the exact
    // load request is read from a real preview rather than reconstructed from authoring evidence.
    eprintln!("setup {index}: preview load");
    let load = preview_load(signed_main, node, tick)?;
    eprintln!("setup {index}: preview load complete");
    let validation_ref = load.state_ref.clone();
    sign_host(node, issuer, &load, window, nonce(index, 0)?)?;
    eprintln!("setup {index}: sign install");
    let install = crate::authority::host::install_effects_request(
        crate::authority::host::InstallEffectsRefs {
            bundle: &node.bundle_ref,
            source_validation: &validation_ref,
        },
        &node.effects,
        tick,
    )?;
    sign_host(node, issuer, &install, window, nonce(index, 1)?)?;
    eprintln!("setup {index}: sign install complete");
    // `serve` admits its first live status operation at the declared startup tick, so the operator
    // must authorize that exact request before the process starts.
    let status = preserves::IOValue::record(preserves::IOValue::symbol("node-service-host-status-v1"), Vec::new());
    let host = crate::driver::process::Host {
        signed_main,
        state_root: &node.path,
        issuer,
        index,
        control: None,
    };
    eprintln!("setup {index}: status authorize");
    crate::driver::flow::authorize(&host, node, &status, tick)?;
    eprintln!("setup {index}: status authorized");
    // Selection is published only after explicit group activation. Startup must reject a selected
    // runtime whose member is not Running; it must not silently defer required admission.
    eprintln!("setup {index}: write effects");
    node.root.write_new(
        &molten::node_state::RelativePath::parse(crate::producer::EFFECTS)?,
        &molten::node_service_host::effects::config::encode(&node.effects)?,
    )?;
    debug_assert!(success);
    debug_assert!(!validation_ref.is_empty());
    eprintln!("setup {index}: complete");
    Ok(())
}

/// Authorize a new serving process without changing the existing runtime or operator trusts.
pub(super) fn authorize_replacement(
    signed_main: &std::path::Path,
    node: &crate::producer::Node,
    issuer: &crate::authority::Issuer,
    position: NodePosition,
) -> crate::producer::Result<molten::node_service_hosting::OperationRequest> {
    let NodePosition { index, tick } = position;
    let startup = molten::codec::record("node-service-host-startup-v1", vec![
        molten::codec::string(crate::producer::ADMISSION),
        molten::codec::u64_value(tick),
    ]);
    node.root
        .write(&molten::node_state::RelativePath::parse(STARTUP)?, &molten::codec::canonical_bytes(&startup)?)?;
    let host = super::process::Host {
        signed_main,
        state_root: &node.path,
        issuer,
        index,
        control: None,
    };
    eprintln!("setup {index}: preview load");
    let load = preview_load(signed_main, node, tick)?;
    eprintln!("setup {index}: preview load complete");
    let install = crate::authority::host::install_effects_request(
        crate::authority::host::InstallEffectsRefs {
            bundle: &node.bundle_ref,
            source_validation: &load.state_ref,
        },
        &node.effects,
        tick,
    )?;
    super::process::sign(&host, node, &install, super::process::SignAt { tick, role: 3 })?;
    let status = super::operations::wire::operation("status", Vec::new());
    super::flow::authorize(&host, node, &status, tick)?;
    debug_assert_eq!(install.logical_tick, tick);
    debug_assert!(!load.state_ref.is_empty());
    Ok(install)
}

fn preview_load(
    signed_main: &std::path::Path,
    node: &crate::producer::Node,
    tick: u64,
) -> crate::producer::Result<molten::node_service_hosting::OperationRequest> {
    let operation = preserves::IOValue::record(preserves::IOValue::symbol("node-service-host-status-v1"), Vec::new());
    node.root.write(
        &molten::node_state::RelativePath::parse("operation.preserves")?,
        &molten::codec::canonical_bytes(&operation)?,
    )?;
    let output = std::process::Command::new(signed_main)
        .args(["node", "service-host", "status", "--state-root"])
        .arg(&node.path)
        .args(["--admission", crate::producer::ADMISSION, "--logical-tick"])
        .arg(tick.to_string())
        .args(["--input", "operation.preserves", "--preview-load"])
        .output()?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    if !output.status.success() {
        return Err(format!("load preview denied: {text}").into());
    }
    let line = text
        .lines()
        .find(|line| line.trim_start().starts_with("<node-service-host-operation-request-v1"))
        .ok_or("missing load preview request")?;
    let parsed = molten::codec::parse_text(line)?;
    let fields = molten::codec::simple_record_fields(&parsed, "node-service-host-operation-request-v1", 5)?;
    debug_assert!(output.status.success());
    debug_assert!(parsed.is_record());
    Ok(molten::node_service_hosting::OperationRequest {
        operation: molten::codec::required_string_field(&fields[0], "load operation")?,
        subject: molten::codec::required_string_field(&fields[1], "load subject")?,
        logical_tick: fields[2].as_u64().ok_or("load tick")??,
        state_ref: molten::codec::required_string_field(&fields[3], "load validation")?,
        input_ref: molten::codec::required_string_field(&fields[4], "load input")?,
    })
}

fn write_startup(node: &crate::producer::Node, tick: u64) -> crate::producer::Result<()> {
    let value = molten::codec::record("node-service-host-startup-v1", vec![
        molten::codec::string(crate::producer::ADMISSION),
        molten::codec::u64_value(tick),
    ]);
    node.root
        .write_new(&molten::node_state::RelativePath::parse(STARTUP)?, &molten::codec::canonical_bytes(&value)?)?;
    Ok(())
}

fn sign_host(
    node: &crate::producer::Node,
    issuer: &crate::authority::Issuer,
    request: &molten::node_service_hosting::OperationRequest,
    window: crate::authority::Window,
    nonce: [u8; 32],
) -> crate::producer::Result<()> {
    let credential = issuer.host_credential(&node.bundle_ref, request, window, nonce)?;
    issuer.write_host_credential(&node.root, &node.bundle_ref, request, &credential)?;
    Ok(())
}

pub fn now() -> crate::producer::Result<u64> {
    // The operator interval is read through the admitted wall clock, not an ambient one.
    molten::world_witness::WallClock::unix_seconds(&mut molten::world_witness::live_clock()?)
        .map_err(|error| format!("{error:?}").into())
}

/// A distinct holder nonce per node and role; the operator root never reuses one.
pub fn nonce(index: u64, role: u8) -> crate::producer::Result<[u8; 32]> {
    let mut nonce = [0u8; 32];
    nonce[0] = role;
    nonce[1] = u8::try_from(index).map_err(|_| "cohort position exceeds one byte")?;
    nonce[31] = 0x7f;
    Ok(nonce)
}
