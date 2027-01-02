type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

pub(super) struct UpgradePlanArgs {
    pub(super) path: FilePath,
    pub(super) session_id: String,
    pub(super) source_state_root: Option<FilePath>,
    pub(super) initiator_ref: Option<String>,
    pub(super) capability_refs: Vec<String>,
    pub(super) policy_refs: Vec<String>,
}

/// Upgrade-plan authority admitted before apply: explicit operator refs plus authenticated source
/// evidence.
pub(super) struct UpgradePlanRequest {
    pub(super) path: FilePath,
    session_id: String,
    initiator_ref: String,
    capability_refs: Vec<String>,
    policy_refs: Vec<String>,
    source_gate: molten::daemon_core::AuthenticatedGate,
}

impl UpgradePlanRequest {
    // r[impl molten.local_rewrite.upgrade_hook_authority]
    pub(super) fn admit(args: UpgradePlanArgs) -> Outcome<Self> {
        let initiator_ref = args.initiator_ref.ok_or_else(|| {
            molten::failures::Failure::invalid_harness("rewrite apply --upgrade-plan-out requires --initiator-ref")
        })?;
        require_refs(std::slice::from_ref(&initiator_ref), "--initiator-ref")?;
        require_refs(&args.capability_refs, "--capability-ref")?;
        require_refs(&args.policy_refs, "--policy-ref")?;
        let source_state_root = args.source_state_root.ok_or_else(|| {
            molten::failures::Failure::invalid_harness(
                "rewrite apply --upgrade-plan-out requires --source-state-root with an operator-selected \
                 source-gate-trust.json",
            )
        })?;
        let root = molten::node_state::DirectoryRoot::open_existing(&source_state_root)?;
        let source_gate = molten::daemon_core::authenticated_gate_with_root(&root)?;
        debug_assert!(!args.capability_refs.is_empty(), "admitted upgrade plan requires capability refs");
        debug_assert!(!args.policy_refs.is_empty(), "admitted upgrade plan requires policy refs");
        Ok(Self {
            path: args.path,
            session_id: args.session_id,
            initiator_ref,
            capability_refs: args.capability_refs,
            policy_refs: args.policy_refs,
            source_gate,
        })
    }

    pub(super) fn apply(
        &self,
        registry: &std::path::Path,
        input: &molten::transforms::RewritePlanInput,
    ) -> Outcome<(molten::transforms::RewriteApply, preserves::IOValue)> {
        molten::transforms::apply_with_upgrade_plan(registry, input, &molten::transforms::RewriteUpgradePlanInput {
            session_id: &self.session_id,
            initiator_ref: &self.initiator_ref,
            capability_refs: &self.capability_refs,
            policy_refs: &self.policy_refs,
            source_gate: &self.source_gate,
        })
    }
}

pub(super) fn run_legacy_audit(source_state_root: Option<&std::path::Path>) -> Outcome<()> {
    let Some(root_path) = source_state_root else {
        return Err(molten::failures::Failure::invalid_harness(
            "rewrite apply --legacy-audit requires --source-state-root",
        ));
    };
    let root = molten::node_state::DirectoryRoot::open_existing(root_path)?;
    let raw = root.read(
        &molten::node_state::RelativePath::parse(molten::daemon_core::SOURCE_GATE_TRUST_FILE)?,
        molten::node_state::MAX_NODE_STATE_FILE_BYTES,
    )?;
    let diag = molten::delegation::noble_admit::audit_legacy_source_gate_trust_json_only(&raw);
    debug_assert!(!diag.is_admitted, "legacy audit must never admit an upgrade plan");
    debug_assert_eq!(diag.byte_len, raw.len() as u64, "legacy audit byte_len must match raw bytes");
    eprintln!(
        "rewrite legacy-audit is_admitted={} is_utf8_json_object={} byte_len={} raw_bytes_blake3={}",
        diag.is_admitted,
        diag.is_utf8_json_object,
        diag.byte_len,
        diag.raw_bytes_blake3.as_hex()
    );
    Err(molten::failures::Failure::invalid_harness(
        "rewrite apply --legacy-audit is strictly read-only and can never admit an upgrade plan",
    ))
}

fn require_refs(refs: &[String], flag: &str) -> Outcome<()> {
    if refs.is_empty() {
        return Err(molten::failures::Failure::invalid_harness(format!(
            "rewrite apply --upgrade-plan-out requires at least one explicit {flag}"
        )));
    }
    for reference in refs {
        molten::codec::validate_content_ref(reference).map_err(|error| {
            molten::failures::Failure::invalid_harness(format!("{flag} must be a canonical content ref: {error}"))
        })?;
    }
    Ok(())
}
