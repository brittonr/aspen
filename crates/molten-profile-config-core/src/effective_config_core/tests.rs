use super::*;

fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

fn source(field: &str, value: &str, source_class: &str, source_ref: Option<String>) -> SourceInput {
    SourceInput {
        field: field.to_string(),
        value: value.to_string(),
        source_class: source_class.to_string(),
        source_ref,
        admitted_override: source_class == "cli-override",
        caveats: Vec::new(),
    }
}

fn valid_input() -> Input {
    Input {
        profile_refs: vec![local_ref("profile")],
        sources: vec![
            source("node.id", "node:local", "profile", Some(local_ref("profile-node"))),
            source("state.root", "target/node", "cli-override", Some(local_ref("cli-state-root"))),
            SourceInput {
                caveats: vec!["local fixture only".to_string()],
                ..source("max.events", "16", "default", None)
            },
        ],
        release_mode: false,
        diagnostics: Vec::new(),
    }
}

// r[verify molten.project.effective_config_readback.artifact]
// r[verify molten.project.effective_config_readback.source_trace]
// r[verify molten.project.effective_config_readback.cli_core]
// r[verify molten.project.effective_config_readback.evidence_only]
#[test]
fn readback_has_stable_canonical_identity() {
    let first = build_readback(&valid_input()).expect("first readback");
    let second = build_readback(&valid_input()).expect("second readback");
    assert_eq!(first.decision, DECISION_PASS);
    assert_eq!(first.fingerprint_ref, second.fingerprint_ref);
    assert!(explain(&first).expect("explain").contains("effective-config ref=blake3:"));
}

#[test]
fn denies_conflicts_hidden_defaults_and_stale_refs() {
    let mut input = valid_input();
    input.release_mode = true;
    input.sources.push(source("node.id", "node:other", "profile", Some(local_ref("other-profile"))));
    input.sources.push(source("policy.ref", "blake3:policy", "ledger", Some("not-a-ref".to_string())));
    let readback = build_readback(&input).expect("readback");
    assert_eq!(readback.decision, DECISION_DENY);
    assert!(readback.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("conflicting-sources:node.id")));
    assert!(readback.diagnostics.iter().any(|diagnostic| diagnostic == "fixture-default-in-release:max.events"));
    assert!(readback.diagnostics.iter().any(|diagnostic| diagnostic.starts_with("stale-ref:ledger:not-a-ref")));
}

#[test]
fn diff_reports_normalized_changes() {
    let left = build_readback(&valid_input()).expect("left");
    let mut changed = valid_input();
    changed.sources.push(source("node.id", "node:local", "cli-override", Some(local_ref("cli-node"))));
    let right = build_readback(&changed).expect("right");
    let diff = diff_readbacks(&left, &right).expect("diff");
    assert_eq!(diff.decision, DECISION_DENY);
    assert!(diff.diagnostics.iter().any(|diagnostic| diagnostic == "changed-source:node.id"));
}

#[test]
fn readback_cannot_authorize_mutation_by_itself() {
    let readback = build_readback(&valid_input()).expect("readback");
    let use_decision =
        evaluate_readback_authorization_use(&readback.fingerprint_ref, "install", &[]).expect("authorization use");
    assert_eq!(use_decision.decision, DECISION_DENY);
    assert!(
        use_decision
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "effective-config-readback-is-evidence-only")
    );
    assert!(use_decision.diagnostics.iter().any(|diagnostic| diagnostic == "missing-subsystem-evidence:install"));
}
