use super::*;

#[test]
fn profile_declares_required_structural_surfaces_and_inventory_rules() {
    // r[verify aspen.ast_grep_runtime_authority_audits.profile]
    // r[verify aspen.ast_grep_runtime_authority_audits.inventory]
    let profile = profile();
    let validation = validate_profile(&profile);

    assert!(validation.valid, "{:?}", validation.diagnostics);
    assert!(
        profile
            .rules
            .iter()
            .any(|rule| { rule.id == "store-ambient-filesystem-call" && rule.posture == RulePosture::Blocking })
    );
    assert!(profile.rules.iter().any(|rule| rule.posture == RulePosture::Inventory));
    assert!(REQUIRED_NON_CLAIMS.iter().all(|required| profile.non_claims.iter().any(|claim| claim == required)));
}

#[test]
fn default_profile_declares_node_state_surface_and_active_blocking_rules() {
    // r[verify molten.evidence_gates.static_audit_content_bound_hashes]
    // r[verify molten.node.cap_std_regression_gate]
    let profile = profile();
    let node_state = profile
        .surfaces
        .iter()
        .find(|surface| surface.id == "node-state-adapters")
        .expect("node-state-adapters surface");
    assert!(node_state.scan_scopes.iter().any(|scope| scope == "src/node/daemon/**/*.rs"));
    for scope in profile.surfaces.iter().flat_map(|surface| &surface.scan_scopes) {
        assert!(!scope.contains(' '), "scan scope {scope:?} must be a path or glob, not prose");
    }
    for rule_id in ["node-state-ambient-filesystem-call", "node-state-root-reacquisition"] {
        let rule = profile.rules.iter().find(|rule| rule.id == rule_id).expect("node-state rule");
        assert_eq!(rule.posture, RulePosture::Blocking);
        assert_eq!(rule.rule_path, format!("tools/ast-grep/runtime-authority/rules/{rule_id}.yml"));
    }

    let mut without_surface = profile.clone();
    without_surface.surfaces.retain(|surface| surface.id != "node-state-adapters");
    let validation = validate_profile(&without_surface);
    assert!(!validation.valid);
    assert!(validation.diagnostics.iter().any(|diagnostic| diagnostic.contains("node-state-adapters")));
}

#[test]
fn node_state_surface_and_rules_cover_the_job_dag_shell_and_kernel() {
    // r[verify molten.node.cap_std_regression_gate]
    // r[verify molten.job_dag.no_std_job_dag_kernel]
    const JOB_DAG_SCOPES: [&str; 8] = [
        "src/job/dag/admission/gatekeeping.rs",
        "src/job/dag/execution/launches.rs",
        "src/job/dag/execution/targeting.rs",
        "src/job/dag/runner/caching.rs",
        "src/job/dag/runner/emit.rs",
        "src/job/dag/runner/ingest.rs",
        "src/job/dag/runner/operators.rs",
        "crates/molten-job-dag-core/src/**/*.rs",
    ];
    let profile = profile();
    let node_state = profile.surfaces.iter().find(|surface| surface.id == "node-state-adapters");
    let surface = node_state.expect("node-state-adapters surface");
    let scopes = surface.scan_scopes.iter().flat_map(|scope| expand_braces(scope)).collect::<Vec<_>>();
    for scope in JOB_DAG_SCOPES {
        assert!(scopes.iter().any(|listed| listed == scope), "surface misses {scope}");
    }
    for (_, bytes) in [
        rule_file!("node-state-ambient-filesystem-call"),
        rule_file!("node-state-root-reacquisition"),
    ] {
        let rule = std::str::from_utf8(bytes).expect("rule yaml");
        for scope in JOB_DAG_SCOPES {
            assert!(rule.contains(&format!("\n  - {scope}\n")), "rule misses {scope}");
        }
    }
}

/// `scope` with its one `{a,b}` alternation expanded, as the surfaces write them.
fn expand_braces(scope: &str) -> Vec<String> {
    match scope.split_once('{').and_then(|(head, rest)| Some((head, rest.split_once('}')?))) {
        Some((head, (choices, tail))) => choices.split(',').map(|choice| format!("{head}{choice}{tail}")).collect(),
        None => vec![scope.to_string()],
    }
}

#[test]
fn node_state_root_reacquisition_finding_is_blocking_and_fails_the_receipt() {
    // r[verify molten.evidence_gates.static_audit_content_bound_hashes]
    // r[verify molten.node.cap_std_regression_gate]
    let profile = profile();
    let rule_bundle_hash = default_rule_bundle_hash(&profile);
    let receipt = build_audit_receipt(scan_input(profile, rule_bundle_hash, vec![finding(FindingSpec {
        rule_id: "node-state-root-reacquisition",
        surface: "node-state-adapters",
        path: "src/node/daemon/live/inbound.rs",
    })]));

    assert!(!receipt.valid());
    assert_eq!(receipt.decision, RECEIPT_DECISION_INVALID);
    let blocking = failed_check(&receipt, "blocking-findings-absent");
    assert!(blocking.diagnostic.contains("node-state-root-reacquisition"), "{}", blocking.diagnostic);
    assert!(receipt.checks.iter().any(|check| check.name == "findings-reference-known-rules" && check.passed));
}

#[test]
fn default_profile_matches_checked_in_rule_yaml() {
    // r[verify molten.evidence_gates.static_audit_content_bound_hashes]
    let profile = profile();
    let first = default_rule_bundle_hash(&profile);
    assert!(is_content_ref(&first));
    let mut reversed = rule_sources(DEFAULT_PROFILE_RULE_FILES);
    reversed.reverse();
    assert_eq!(rule_bundle_hash(&profile, &reversed).expect("reordered rule sources"), first);
}

#[test]
fn editing_a_rule_yaml_pattern_changes_rule_bundle_hash_and_requires_a_fresh_scan() {
    // r[verify aspen.ast_grep_runtime_authority_audits.identity]
    // r[verify molten.evidence_gates.static_audit_content_bound_hashes]
    let profile = profile();
    let original = default_rule_bundle_hash(&profile);
    let receipt = build_audit_receipt(scan_input(profile.clone(), original.clone(), Vec::new()));

    let rule_path = "tools/ast-grep/runtime-authority/rules/node-state-root-reacquisition.yml";
    let (_, original_bytes) = DEFAULT_PROFILE_RULE_FILES
        .iter()
        .find(|(path, _)| *path == rule_path)
        .expect("node-state rule bytes");
    let mut edited_bytes = original_bytes.to_vec();
    edited_bytes.extend_from_slice(b"    - pattern: Dir::open_ambient_dir_with($$$ARGS)\n");
    let edited_sources = DEFAULT_PROFILE_RULE_FILES
        .iter()
        .map(|(path, bytes)| ContentSource {
            path,
            bytes: if *path == rule_path {
                edited_bytes.as_slice()
            } else {
                bytes
            },
        })
        .collect::<Vec<_>>();
    let edited = rule_bundle_hash(&profile, &edited_sources).expect("edited rule bundle hash");

    assert_ne!(edited, original);
    assert!(!requires_fresh_scan(&receipt, &original));
    assert!(requires_fresh_scan(&receipt, &edited));
}

#[test]
fn rule_bundle_hash_rejects_missing_undeclared_duplicate_or_mismatched_rule_sources() {
    // r[verify molten.evidence_gates.static_audit_content_bound_hashes]
    let profile = profile();
    let mut missing = rule_sources(DEFAULT_PROFILE_RULE_FILES);
    missing.retain(|source| !source.path.ends_with("node-state-root-reacquisition.yml"));
    let error = rule_bundle_hash(&profile, &missing).unwrap_err();
    assert!(error.to_string().contains("node-state-root-reacquisition"), "{error}");
    assert_eq!(error.class(), Some(molten_node_host::error::FailureClass::MalformedObservation));

    let mut undeclared = rule_sources(DEFAULT_PROFILE_RULE_FILES);
    undeclared.push(ContentSource {
        path: "tools/ast-grep/runtime-authority/rules/molten-bpf-loader-library.yml",
        bytes: b"id: molten-bpf-loader-library\nmetadata:\n  posture: blocking\n",
    });
    assert!(rule_bundle_hash(&profile, &undeclared).unwrap_err().to_string().contains("not declared"));

    let mut duplicate = rule_sources(DEFAULT_PROFILE_RULE_FILES);
    duplicate.push(duplicate[0]);
    assert!(rule_bundle_hash(&profile, &duplicate).unwrap_err().to_string().contains("twice"));

    let demoted = DEFAULT_PROFILE_RULE_FILES
        .iter()
        .map(|(path, bytes)| ContentSource {
            path,
            bytes: if path.ends_with("node-state-root-reacquisition.yml") {
                b"id: node-state-root-reacquisition\nmetadata:\n  posture: inventory\n".as_slice()
            } else {
                bytes
            },
        })
        .collect::<Vec<_>>();
    assert!(rule_bundle_hash(&profile, &demoted).unwrap_err().to_string().contains("posture blocking"));
    assert!(rule_bundle_hash(&profile, &[]).is_err());
}
