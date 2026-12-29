type Command = super::RewriteCommand;
type FilePath = std::path::PathBuf;
type Outcome<T> = molten::failures::Result<T>;

pub(super) fn run(command: Command) -> Outcome<()> {
    match command {
        command @ Command::Find { .. } => find(command),
        command @ Command::Preview { .. } => preview(command),
        command @ Command::Apply { .. } => apply(command),
        Command::Show { artifact } => show(artifact),
    }
}

fn find(command: Command) -> Outcome<()> {
    let Command::Find {
        registry,
        pattern_kind,
        pattern,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
        matches_out,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("find"));
    };
    let query = rewrite_query(super::input::QueryCliInput {
        pattern_kind,
        pattern,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
    })?;
    let found = molten::transforms::find(&registry, &query)?;
    if let Some(path) = matches_out.as_ref() {
        let value = molten::codec::record("rewrite-matches", vec![molten::codec::sequence(
            found.matches.iter().map(|rewrite_match| rewrite_match.value.clone()).collect(),
        )]);
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&value)?)?;
    }
    crate::cli::shared::io::emit_named_receipt(receipt_out.as_ref(), "rewrite receipt", &found.receipt_value)?;
    for rewrite_match in &found.matches {
        println!("{} {} {}", rewrite_match.artifact_ref, rewrite_match.kind, rewrite_match.bindings.len());
    }
    eprintln!("rewrite find matches={} query={}", found.matches.len(), found.query_ref);
    Ok(())
}

fn preview(command: Command) -> Outcome<()> {
    let Command::Preview {
        registry,
        from,
        to,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
        plan_out,
        receipt_out,
    } = command
    else {
        return Err(wrong_handler("preview"));
    };
    let input = rewrite_plan_input(super::input::PlanCliInput {
        from,
        to,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
    })?;
    let preview = molten::transforms::preview(&registry, &input)?;
    if let Some(path) = plan_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&preview.plan_value)?)?;
    }
    crate::cli::shared::io::emit_named_receipt(receipt_out.as_ref(), "rewrite receipt", &preview.receipt_value)?;
    for diff in &preview.diffs {
        println!("{} {} {}", diff.artifact_ref, diff.old_payload_ref, diff.new_payload_ref);
    }
    eprintln!(
        "rewrite preview decision={} diffs={} plan={}",
        if preview.diffs.is_empty() { "deny" } else { "pass" },
        preview.diffs.len(),
        preview.plan_ref
    );
    Ok(())
}

fn apply(command: Command) -> Outcome<()> {
    let Command::Apply {
        registry,
        from,
        to,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
        plan_out,
        receipt_out,
        upgrade_plan_out,
        session_id,
        source_state_root,
        legacy_audit,
        initiator_ref,
        capability_refs,
        policy_refs,
    } = command
    else {
        return Err(wrong_handler("apply"));
    };
    let input = rewrite_plan_input(super::input::PlanCliInput {
        from,
        to,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
    })?;
    if legacy_audit {
        let Some(root_path) = source_state_root.as_ref() else {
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
        eprintln!(
            "rewrite legacy-audit is_admitted={} is_utf8_json_object={} byte_len={} raw_bytes_blake3={}",
            diag.is_admitted,
            diag.is_utf8_json_object,
            diag.byte_len,
            diag.raw_bytes_blake3.as_hex()
        );
        return Err(molten::failures::Failure::invalid_harness(
            "rewrite apply --legacy-audit is strictly read-only and can never admit an upgrade plan",
        ));
    }
    // Admit the upgrade-plan authority before any registry mutation, so a refusal leaves no plan and no
    // rewrite.
    let upgrade = upgrade_plan_out
        .map(|path| {
            UpgradePlanRequest::admit(UpgradePlanArgs {
                path,
                session_id,
                source_state_root,
                initiator_ref,
                capability_refs,
                policy_refs,
            })
        })
        .transpose()?;
    let (applied, upgrade_plan) = if let Some(upgrade) = upgrade.as_ref() {
        let (applied, plan) = upgrade.apply(&registry, &input)?;
        (applied, Some((&upgrade.path, plan)))
    } else {
        (molten::transforms::apply(&registry, &input)?, None)
    };
    if let Some(path) = plan_out.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(&applied.preview.plan_value)?)?;
    }
    if let Some((path, plan)) = upgrade_plan.as_ref() {
        crate::cli::shared::io::write_file(path, &molten::codec::to_text(plan)?)?;
    }
    crate::cli::shared::io::emit_named_receipt(receipt_out.as_ref(), "rewrite receipt", &applied.receipt_value)?;
    for installed in &applied.installed {
        println!("{} {} {}", installed.old_artifact_ref, installed.new_artifact_ref, installed.install_receipt_ref);
    }
    eprintln!("rewrite apply installed={} plan={}", applied.installed.len(), applied.preview.plan_ref);
    Ok(())
}

struct UpgradePlanArgs {
    path: FilePath,
    session_id: String,
    source_state_root: Option<FilePath>,
    initiator_ref: Option<String>,
    capability_refs: Vec<String>,
    policy_refs: Vec<String>,
}

/// Upgrade-plan authority admitted before apply: explicit operator refs plus authenticated source
/// evidence.
struct UpgradePlanRequest {
    path: FilePath,
    session_id: String,
    initiator_ref: String,
    capability_refs: Vec<String>,
    policy_refs: Vec<String>,
    source_gate: molten::daemon_core::AuthenticatedGate,
}

impl UpgradePlanRequest {
    // r[impl molten.local_rewrite.upgrade_hook_authority]
    fn admit(args: UpgradePlanArgs) -> Outcome<Self> {
        let initiator_ref = args.initiator_ref.ok_or_else(|| {
            molten::failures::Failure::invalid_harness("rewrite apply --upgrade-plan-out requires --initiator-ref")
        })?;
        require_cli_refs(std::slice::from_ref(&initiator_ref), "--initiator-ref")?;
        require_cli_refs(&args.capability_refs, "--capability-ref")?;
        require_cli_refs(&args.policy_refs, "--policy-ref")?;
        let source_state_root = args.source_state_root.ok_or_else(|| {
            molten::failures::Failure::invalid_harness(
                "rewrite apply --upgrade-plan-out requires --source-state-root with an operator-selected \
                 source-gate-trust.json",
            )
        })?;
        let root = molten::node_state::DirectoryRoot::open_existing(&source_state_root)?;
        let source_gate = molten::daemon_core::authenticated_gate_with_root(&root)?;
        Ok(Self {
            path: args.path,
            session_id: args.session_id,
            initiator_ref,
            capability_refs: args.capability_refs,
            policy_refs: args.policy_refs,
            source_gate,
        })
    }

    fn apply(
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

fn require_cli_refs(refs: &[String], flag: &str) -> Outcome<()> {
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

fn show(artifact: FilePath) -> Outcome<()> {
    let value = crate::cli::shared::io::read_preserves_file(&artifact)?;
    println!("{}", molten::transforms::rewrite_summary(&value)?);
    Ok(())
}

fn rewrite_query(input: super::input::QueryCliInput) -> Outcome<molten::transforms::RewriteQueryInput> {
    Ok(molten::transforms::RewriteQueryInput {
        artifact_kinds: input.artifact_kinds,
        root_refs: input.root_refs,
        include_dependencies: input.dependency_inclusion_enabled,
        pattern: cli_rewrite_pattern(&input.pattern_kind, &input.pattern)?,
        policy_refs: vec![cli_rewrite_ref("query-policy", &input.pattern_kind)?],
        capability_refs: vec![cli_rewrite_ref("query-capability", &input.pattern_kind)?],
        hidden_refs: input.hidden_refs,
    })
}

fn rewrite_plan_input(input: super::input::PlanCliInput) -> Outcome<molten::transforms::RewritePlanInput> {
    Ok(molten::transforms::RewritePlanInput {
        query: rewrite_query(super::input::QueryCliInput {
            pattern_kind: "string-equals".to_string(),
            pattern: input.from.clone(),
            artifact_kinds: input.artifact_kinds,
            root_refs: input.root_refs,
            dependency_inclusion_enabled: input.dependency_inclusion_enabled,
            hidden_refs: input.hidden_refs,
        })?,
        replacement: molten::transforms::RewriteReplacement::StringValue {
            from: input.from.clone(),
            to: input.to,
        },
        planner_ref: cli_rewrite_ref("planner", &input.from)?,
        policy_refs: vec![cli_rewrite_ref("plan-policy", &input.from)?],
        capability_refs: vec![cli_rewrite_ref("plan-capability", &input.from)?],
        transcript_refs: vec![cli_rewrite_ref("transcript", &input.from)?],
        schema_migration_recipe_refs: vec![cli_rewrite_ref("schema-migration", &input.from)?],
    })
}

fn cli_rewrite_pattern(kind: &str, pattern: &str) -> Outcome<molten::transforms::RewritePattern> {
    match kind {
        "any" => Ok(molten::transforms::RewritePattern::Any),
        "artifact-kind" => Ok(molten::transforms::RewritePattern::ArtifactKind(pattern.to_string())),
        "record-label" => Ok(molten::transforms::RewritePattern::RecordLabel(pattern.to_string())),
        "string-equals" => Ok(molten::transforms::RewritePattern::StringEquals(pattern.to_string())),
        "string-contains" => Ok(molten::transforms::RewritePattern::StringContains(pattern.to_string())),
        "schema-shape-kind" => Ok(molten::transforms::RewritePattern::SchemaShapeKind(pattern.to_string())),
        "ref-contains" => Ok(molten::transforms::RewritePattern::RefContains(pattern.to_string())),
        other => Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported rewrite pattern kind {other}; expected any, artifact-kind, record-label, string-equals, \
             string-contains, schema-shape-kind, or ref-contains"
        ))),
    }
}

fn cli_rewrite_ref(kind: &str, label: &str) -> Outcome<String> {
    molten::transforms::default_local_ref(kind, label)
}

fn wrong_handler(name: &str) -> molten::failures::Failure {
    molten::failures::Failure::invalid_harness(format!("rewrite {name} handler called with another command"))
}

/// Strictly verifies a canonical `kamacite-preserves-packed-canonical-v2` `source-gate-trust`
/// envelope inside `root` against externally supplied [`PinnedTrustRootSet`].
// r[impl molten.trust.noble_admit_core_and_pinned_trust_root]
// r[impl molten.preserves.kamacite_envelope_canonical_v2]
pub fn admit_source_gate_trust_v2_from_root(
    root: &molten::node_state::DirectoryRoot,
    pinned_roots: &molten::delegation::noble_admit::PinnedTrustRootSet,
) -> Outcome<molten::delegation::noble_admit::AdmittedSourceGateTrust> {
    let envelope_bytes = root.read(
        &molten::node_state::RelativePath::parse(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE)?,
        molten_preserves_core::kamacite_v2::MAX_VEIN_ENVELOPE_BYTES,
    )?;
    molten::delegation::noble_admit::verify_source_gate_trust_ed25519_with_set(&envelope_bytes, pinned_roots).map_err(
        |error| molten::failures::Failure::invalid_harness(format!("rewrite source-gate-trust v2 denied: {error}")),
    )
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::*;

    fn rewrite_test_signing_key(seed_byte: u8) -> ed25519_dalek::SigningKey {
        ed25519_dalek::SigningKey::from_bytes(&[seed_byte; 32])
    }

    fn rewrite_pinned_test_root_set() -> molten::delegation::noble_admit::PinnedTrustRootSet {
        static REWRITE_PINNED_PK: OnceLock<[u8; 32]> = OnceLock::new();
        let pk = REWRITE_PINNED_PK.get_or_init(|| rewrite_test_signing_key(0x55).verifying_key().to_bytes());
        let pinned_root =
            molten::delegation::noble_admit::PinnedTrustRoot::from_compiled_anchor("rewrite-test-root", pk)
                .expect("compiled anchor");
        molten::delegation::noble_admit::PinnedTrustRootSet::from_pinned_roots(vec![pinned_root]).expect("set")
    }

    #[test]
    fn rewrite_source_gate_trust_v2_admits_pinned_root_and_denies_self_signed_and_legacy_audit() {
        let operator_key = rewrite_test_signing_key(0x55);
        let attacker_key = rewrite_test_signing_key(0xaa);
        let pinned_set = rewrite_pinned_test_root_set();

        let workspace = crate::test_support::process_workspace("rewrite-source-gate-v2").expect("workspace");
        let valid_dir = workspace.join("valid");
        std::fs::create_dir_all(&valid_dir).expect("mkdir valid");
        let valid_env = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
            molten::delegation::noble_admit::SourceGateTrustSignInput {
                host: "aspen1",
                molten_bin_path: "/run/current-system/sw/bin/molten",
                molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"bin"),
                fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
                fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
            },
            &operator_key,
        )
        .expect("seal valid");
        std::fs::write(
            valid_dir.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
            valid_env.canonical_bytes(),
        )
        .expect("write v2");

        let root = molten::node_state::DirectoryRoot::open_existing(&valid_dir).expect("open root");
        let admitted = admit_source_gate_trust_v2_from_root(&root, &pinned_set).expect("admit valid v2");
        assert_eq!(admitted.claims.host, "aspen1");
        assert!(admitted.non_claims.is_asymmetric_signature_verified);
        assert!(!admitted.non_claims.is_legacy_json_fallback_used);

        // Self-signed attacker envelope fails closed.
        let attacker_dir = workspace.join("attacker");
        std::fs::create_dir_all(&attacker_dir).expect("mkdir attacker");
        let attacker_env = molten::delegation::noble_admit::sign_and_seal_source_gate_trust_envelope(
            molten::delegation::noble_admit::SourceGateTrustSignInput {
                host: "aspen1",
                molten_bin_path: "/run/current-system/sw/bin/molten",
                molten_bin_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"bin"),
                fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
                fleet_tcb_pins_blake3: molten_preserves_core::kamacite_v2::CanonicalBlake3Hex::of_bytes(b"pins"),
            },
            &attacker_key,
        )
        .expect("seal attacker");
        std::fs::write(
            attacker_dir.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
            attacker_env.canonical_bytes(),
        )
        .expect("write attacker v2");
        let attacker_root = molten::node_state::DirectoryRoot::open_existing(&attacker_dir).expect("open attacker");
        assert!(admit_source_gate_trust_v2_from_root(&attacker_root, &pinned_set).is_err());

        // Legacy JSON written under v2 filename is denied fail-closed.
        let legacy_dir = workspace.join("legacy");
        std::fs::create_dir_all(&legacy_dir).expect("mkdir legacy");
        std::fs::write(
            legacy_dir.join(molten::delegation::noble_admit::SOURCE_GATE_TRUST_V2_FILE),
            br#"{"schema":"molten-node-source-trust-v1"}"#,
        )
        .expect("write legacy");
        let legacy_root = molten::node_state::DirectoryRoot::open_existing(&legacy_dir).expect("open legacy");
        assert!(admit_source_gate_trust_v2_from_root(&legacy_root, &pinned_set).is_err());
    }
}
