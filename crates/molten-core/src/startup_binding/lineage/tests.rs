use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn reference() -> String {
    format!("blake3:{}", "a".repeat(64))
}

fn store(name: &str) -> String {
    format!("/nix/store/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa-{name}")
}

fn fixture_with(profile: &Profile, roots: &[String]) -> Closure {
    let graphs = profile
        .roles
        .iter()
        .map(|role| Graph {
            role: (*role).into(),
            graph_ref: reference(),
            paths: roots.iter().map(|root| format!("{root}-{role}")).collect(),
        })
        .collect::<Vec<_>>();
    let mut paths = graphs
        .iter()
        .flat_map(|graph| graph.paths.iter())
        .map(|path| MeasuredPath {
            path: path.clone(),
            nar_ref: reference(),
        })
        .collect::<Vec<_>>();
    paths.sort_by(|left, right| left.path.cmp(&right.path));
    debug_assert_eq!(graphs.len(), profile.roles.len());
    debug_assert_eq!(paths.len(), profile.roles.len().saturating_mul(roots.len()));
    Closure {
        schema: profile.schema.into(),
        graphs,
        paths,
    }
}

fn fixture() -> Closure {
    fixture_with(&BUILD, &[store("root")])
}

// r[verify molten.startup_binding.producer]
#[test]
fn complete_distinct_compiler_cohorts_admit_and_shared_paths_are_measured_once() {
    let mut closure = fixture();
    assert_eq!(validate(&closure, &closure.graphs, &BUILD), Ok(()));
    let removed = closure.graphs[3].paths[0].clone();
    closure.graphs[3].paths = closure.graphs[0].paths.clone();
    closure.paths.retain(|path| path.path != removed);
    assert_eq!(validate(&closure, &closure.graphs, &BUILD), Ok(()));
}

// r[verify molten.startup_binding.producer]
#[test]
fn missing_gate_compiler_graph_or_measurement_cannot_satisfy_candidate_closure() {
    let closure = fixture();
    let mut missing_graph = closure.clone();
    missing_graph.graphs.remove(4);
    assert_eq!(validate(&missing_graph, &missing_graph.graphs, &BUILD), Err(Issue::MissingGraph));
    let mut missing_nar = closure.clone();
    let compiler_path = &closure.graphs[4].paths[0];
    missing_nar.paths.retain(|path| &path.path != compiler_path);
    assert_eq!(validate(&missing_nar, &closure.graphs, &BUILD), Err(Issue::IncompletePaths));
    let mut observed = closure.graphs.clone();
    observed[4].graph_ref = format!("blake3:{}", "b".repeat(64));
    assert_eq!(validate(&closure, &observed, &BUILD), Err(Issue::GraphMismatch));
}

// r[verify molten.startup_binding.runtime_closure]
#[test]
fn runtime_profile_measures_only_the_candidate_runtime_role_and_never_a_derivation() {
    let runtime = fixture_with(&RUNTIME, &[store("glibc"), store("molten")]);
    assert_eq!(validate(&runtime, &runtime.graphs, &RUNTIME), Ok(()));
    let build = fixture();
    assert_eq!(validate(&build, &build.graphs, &RUNTIME), Err(Issue::Schema));
    let mut relabeled = build.clone();
    relabeled.schema = RUNTIME.schema.into();
    assert_eq!(validate(&relabeled, &relabeled.graphs, &RUNTIME), Err(Issue::MissingGraph));
    let derivation = fixture_with(&RUNTIME, &[store("molten.drv")]);
    let mut with_derivation = derivation.clone();
    with_derivation.graphs[0].paths = vec![store("molten.drv")];
    with_derivation.paths[0].path = store("molten.drv");
    assert_eq!(validate(&with_derivation, &with_derivation.graphs, &RUNTIME), Err(Issue::DerivationPath));
    assert_eq!(validate(&with_derivation, &with_derivation.graphs, &BUILD), Err(Issue::Schema));
}

fn actual(closure: &Closure, output: &str, extra: &[String]) -> Vec<String> {
    let mut paths = closure.paths.iter().map(|measured| measured.path.clone()).collect::<Vec<_>>();
    paths.push(output.into());
    paths.extend(extra.iter().cloned());
    paths
}

// r[verify molten.startup_binding.runtime_closure]
#[test]
fn output_closure_must_be_exactly_the_runtime_listing_plus_the_output() {
    let runtime = fixture_with(&RUNTIME, &[store("glibc"), store("molten")]);
    let output = store("molten-node-source-binding-v2");
    assert_eq!(validate_output_closure(&runtime, &output, &actual(&runtime, &output, &[])), Ok(()));
    let loaded = store("libunlisted");
    assert_eq!(
        validate_output_closure(&runtime, &output, &actual(&runtime, &output, &[loaded])),
        Err(Issue::UnlistedReference)
    );
    let attestation = store("molten-node-source-binding-v2-attestation");
    assert_eq!(
        validate_output_closure(&runtime, &output, &actual(&runtime, &output, &[attestation])),
        Err(Issue::UnlistedReference)
    );
    assert_eq!(
        validate_output_closure(&runtime, &output, &actual(&runtime, &output, &[store("molten.drv")])),
        Err(Issue::DerivationPath)
    );
    let mut omitted = actual(&runtime, &output, &[]);
    omitted.remove(0);
    assert_eq!(validate_output_closure(&runtime, &output, &omitted), Err(Issue::UnlistedReference));
    let without_output = actual(&runtime, &output, &[]).into_iter().filter(|path| path != &output).collect::<Vec<_>>();
    assert_eq!(validate_output_closure(&runtime, &output, &without_output), Err(Issue::InvalidPath));
}

#[test]
fn store_root_and_output_closure_admit_mantle_store_and_reject_escapes() {
    let mantle_runtime = fixture_with(&RUNTIME, &[
        String::from("/mantle/store/0123456789abcdef0123456789abcdef-glibc"),
        String::from("/mantle/store/0123456789abcdef0123456789abcdef-molten"),
    ]);
    let mantle_output = String::from("/mantle/store/0123456789abcdef0123456789abcdef-onixos-system-aspen2");
    assert_eq!(
        validate_output_closure(&mantle_runtime, &mantle_output, &actual(&mantle_runtime, &mantle_output, &[])),
        Ok(())
    );
    assert!(is_store_root(&mantle_output));
    assert!(!is_store_root("/mantle/store/../etc/shadow"));
    assert!(!is_store_root("/tmp/fake-output"));
}
