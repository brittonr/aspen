#[path = "ops/hook.rs"]
mod hook;
#[cfg(test)]
#[path = "ops/tests.rs"]
mod tests;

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
    let query = rewrite_query(super::params::QueryRequest {
        pattern_kind,
        pattern,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
    })?;
    let found = molten::transforms::find(&registry, &query)?;
    debug_assert!(!found.query_ref.is_empty(), "rewrite find query ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "rewrite find registry path must be non-empty");
    if let Some(path) = matches_out.as_ref() {
        let value = molten::codec::record("rewrite-matches", vec![molten::codec::sequence(
            found.matches.iter().map(|rewrite_match| rewrite_match.value.clone()).collect(),
        )]);
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "rewrite receipt", &found.receipt_value)?;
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
    let input = rewrite_plan_input(super::params::PlanRequest {
        from,
        to,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
    })?;
    let preview = molten::transforms::preview(&registry, &input)?;
    debug_assert!(!preview.plan_ref.is_empty(), "rewrite preview plan ref must be non-empty");
    debug_assert!(!registry.as_os_str().is_empty(), "rewrite preview registry path must be non-empty");
    if let Some(path) = plan_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&preview.plan_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "rewrite receipt", &preview.receipt_value)?;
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
    let input = rewrite_plan_input(super::params::PlanRequest {
        from,
        to,
        artifact_kinds,
        root_refs,
        dependency_inclusion_enabled,
        hidden_refs,
    })?;
    if legacy_audit {
        return hook::run_legacy_audit(source_state_root.as_deref());
    }
    let upgrade_req = upgrade_plan_out
        .map(|path| {
            hook::UpgradePlanRequest::admit(hook::UpgradePlanArgs {
                path,
                session_id,
                source_state_root,
                initiator_ref,
                capability_refs,
                policy_refs,
            })
        })
        .transpose()?;
    let (applied, upgrade_plan) = if let Some(req) = upgrade_req.as_ref() {
        let (applied, plan) = req.apply(&registry, &input)?;
        (applied, Some((&req.path, plan)))
    } else {
        (molten::transforms::apply(&registry, &input)?, None)
    };
    debug_assert!(!applied.preview.plan_ref.is_empty(), "rewrite apply plan ref must be non-empty");
    debug_assert_eq!(upgrade_plan.is_some(), upgrade_req.is_some(), "upgrade plan presence must match request");
    if let Some(path) = plan_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&applied.preview.plan_value)?)?;
    }
    if let Some((path, plan)) = upgrade_plan.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(plan)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "rewrite receipt", &applied.receipt_value)?;
    for installed in &applied.installed {
        println!("{} {} {}", installed.old_artifact_ref, installed.new_artifact_ref, installed.install_receipt_ref);
    }
    eprintln!("rewrite apply installed={} plan={}", applied.installed.len(), applied.preview.plan_ref);
    Ok(())
}

fn show(artifact: FilePath) -> Outcome<()> {
    let value = crate::app::shared::io::read_preserves_file(&artifact)?;
    println!("{}", molten::transforms::rewrite_summary(&value)?);
    Ok(())
}

fn rewrite_query(input: super::params::QueryRequest) -> Outcome<molten::transforms::RewriteQueryInput> {
    Ok(molten::transforms::RewriteQueryInput {
        artifact_kinds: input.artifact_kinds,
        root_refs: input.root_refs,
        include_dependencies: input.dependency_inclusion_enabled,
        pattern: parse_rewrite_pattern(PatternSpec {
            kind: &input.pattern_kind,
            pattern: &input.pattern,
        })?,
        policy_refs: vec![build_rewrite_ref(RefSpec {
            kind: "query-policy",
            label: &input.pattern_kind,
        })?],
        capability_refs: vec![build_rewrite_ref(RefSpec {
            kind: "query-capability",
            label: &input.pattern_kind,
        })?],
        hidden_refs: input.hidden_refs,
    })
}

fn rewrite_plan_input(input: super::params::PlanRequest) -> Outcome<molten::transforms::RewritePlanInput> {
    Ok(molten::transforms::RewritePlanInput {
        query: rewrite_query(super::params::QueryRequest {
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
        planner_ref: build_rewrite_ref(RefSpec {
            kind: "planner",
            label: &input.from,
        })?,
        policy_refs: vec![build_rewrite_ref(RefSpec {
            kind: "plan-policy",
            label: &input.from,
        })?],
        capability_refs: vec![build_rewrite_ref(RefSpec {
            kind: "plan-capability",
            label: &input.from,
        })?],
        transcript_refs: vec![build_rewrite_ref(RefSpec {
            kind: "transcript",
            label: &input.from,
        })?],
        schema_migration_recipe_refs: vec![build_rewrite_ref(RefSpec {
            kind: "schema-migration",
            label: &input.from,
        })?],
    })
}

struct PatternSpec<'a> {
    kind: &'a str,
    pattern: &'a str,
}

fn parse_rewrite_pattern(spec: PatternSpec<'_>) -> Outcome<molten::transforms::RewritePattern> {
    let PatternSpec { kind, pattern } = spec;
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

struct RefSpec<'a> {
    kind: &'a str,
    label: &'a str,
}

fn build_rewrite_ref(spec: RefSpec<'_>) -> Outcome<String> {
    molten::transforms::default_local_ref(molten::transforms::LocalRefTarget {
        kind: spec.kind,
        label: spec.label,
    })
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
