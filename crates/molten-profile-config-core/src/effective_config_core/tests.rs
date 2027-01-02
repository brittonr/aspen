use super::*;

fn local_ref(label: &str) -> String {
    molten_preserves_shell::content_ref_from_bytes(label.as_bytes())
}

struct SourceSpec<'a> {
    field: &'a str,
    value: &'a str,
    source_class: &'a str,
    source_ref: Option<String>,
}

fn source(spec: SourceSpec<'_>) -> SourceInput {
    SourceInput {
        field: spec.field.to_string(),
        value: spec.value.to_string(),
        source_class: spec.source_class.to_string(),
        source_ref: spec.source_ref,
        admitted_override: spec.source_class == "cli-override",
        caveats: Vec::new(),
    }
}

fn valid_input() -> Input {
    Input {
        profile_refs: vec![local_ref("profile")],
        sources: vec![
            source(SourceSpec {
                field: "node.id",
                value: "node:local",
                source_class: "profile",
                source_ref: Some(local_ref("profile-node")),
            }),
            source(SourceSpec {
                field: "state.root",
                value: "target/node",
                source_class: "cli-override",
                source_ref: Some(local_ref("cli-state-root")),
            }),
            SourceInput {
                caveats: vec!["local fixture only".to_string()],
                ..source(SourceSpec {
                    field: "max.events",
                    value: "16",
                    source_class: "default",
                    source_ref: None,
                })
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
    input.sources.push(source(SourceSpec {
        field: "node.id",
        value: "node:other",
        source_class: "profile",
        source_ref: Some(local_ref("other-profile")),
    }));
    input.sources.push(source(SourceSpec {
        field: "policy.ref",
        value: "blake3:policy",
        source_class: "ledger",
        source_ref: Some("not-a-ref".to_string()),
    }));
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
    changed.sources.push(source(SourceSpec {
        field: "node.id",
        value: "node:local",
        source_class: "cli-override",
        source_ref: Some(local_ref("cli-node")),
    }));
    let right = build_readback(&changed).expect("right");
    let diff = diff_readbacks(&left, &right).expect("diff");
    assert_eq!(diff.decision, DECISION_DENY);
    assert!(diff.diagnostics.iter().any(|diagnostic| diagnostic == "changed-source:node.id"));
}

#[test]
fn readback_cannot_authorize_mutation_by_itself() {
    let readback = build_readback(&valid_input()).expect("readback");
    let use_decision = evaluate_readback_authorization_use(ReadbackAuthorizationInput {
        readback_ref: &readback.fingerprint_ref,
        requested_gate: "install",
        subsystem_evidence_refs: &[],
    })
    .expect("authorization use");
    assert_eq!(use_decision.decision, DECISION_DENY);
    assert!(
        use_decision
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic == "effective-config-readback-is-evidence-only")
    );
    assert!(use_decision.diagnostics.iter().any(|diagnostic| diagnostic == "missing-subsystem-evidence:install"));
}
