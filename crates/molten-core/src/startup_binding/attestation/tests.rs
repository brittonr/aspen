use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

fn reference(byte: char) -> String {
    format!("blake3:{}", byte.to_string().repeat(64))
}

fn store(name: &str) -> String {
    format!("/nix/store/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb-{name}")
}

fn closure_for(
    profile: &super::super::closure::Profile,
    roles: &[(&str, Vec<String>)],
) -> super::super::closure::Closure {
    let graphs = roles
        .iter()
        .map(|(role, paths)| super::super::closure::Graph {
            role: (*role).into(),
            graph_ref: reference('7'),
            paths: paths.clone(),
        })
        .collect::<Vec<_>>();
    let union = graphs
        .iter()
        .flat_map(|graph| graph.paths.iter().cloned())
        .collect::<alloc::collections::BTreeSet<_>>();
    debug_assert_eq!(graphs.len(), roles.len());
    debug_assert!(!profile.schema.is_empty());
    super::super::closure::Closure {
        schema: profile.schema.into(),
        graphs,
        paths: union
            .into_iter()
            .map(|path| super::super::closure::MeasuredPath {
                path,
                nar_ref: reference('8'),
            })
            .collect(),
    }
}

struct Pair {
    binding: super::super::Binding,
    manifest: Manifest,
    runtime: super::super::closure::Closure,
    build: super::super::closure::Closure,
}

fn pair() -> Pair {
    let runtime_paths = vec![store("glibc"), store("rust_molten")];
    let runtime = closure_for(&super::super::closure::RUNTIME, &[("candidate-runtime", runtime_paths.clone())]);
    let roles = super::super::closure::ROLES.map(|role| match role {
        "candidate-runtime" => (role, runtime_paths.clone()),
        "candidate-build" => (role, vec![store("glibc"), store("rust_molten.drv")]),
        _ => (role, vec![store(role)]),
    });
    let build = closure_for(&super::super::closure::BUILD, &roles);
    let binding = super::super::Binding {
        schema: super::super::SCHEMA.into(),
        producer_profile: super::super::PRODUCER_PROFILE.into(),
        executable_ref: reference('a'),
        source_ref: reference('b'),
        dependencies_ref: reference('c'),
        toolchain_ref: reference('d'),
        policy_ref: reference('e'),
        profile_ref: reference('f'),
        provenance_ref: reference('1'),
        artifacts: vec![super::super::Artifact {
            role: "gate-receipt".into(),
            content_ref: reference('2'),
        }],
    };
    let manifest = Manifest {
        schema: SCHEMA.into(),
        executable_ref: reference('a'),
        source_ref: reference('b'),
        toolchain_ref: reference('d'),
        policy_ref: reference('e'),
        profile_ref: reference('f'),
        build_closure_ref: reference('1'),
        derivation_ref: reference('3'),
        derivation: store("rust_molten.drv"),
        candidate: store("rust_molten"),
    };
    debug_assert_eq!(binding.provenance_ref, manifest.build_closure_ref);
    debug_assert_eq!(binding.executable_ref, manifest.executable_ref);
    Pair {
        binding,
        manifest,
        runtime,
        build,
    }
}

fn check(pair: &Pair, build_closure_ref: &str) -> Result<(), Issue> {
    let derivation_ref = reference('3');
    verify(&pair.binding, &pair.manifest, &pair.runtime, &pair.build, &Observation {
        build_closure_ref,
        derivation_ref: &derivation_ref,
    })
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn a_matching_pair_is_accepted() {
    assert_eq!(check(&pair(), &reference('1')), Ok(()));
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn a_provenance_ref_that_names_other_build_closure_bytes_is_rejected() {
    let good = pair();
    assert_eq!(check(&good, &reference('4')), Err(Issue::ProvenanceMismatch));
    let mut manifest_only = pair();
    manifest_only.manifest.build_closure_ref = reference('4');
    assert_eq!(check(&manifest_only, &reference('1')), Err(Issue::ProvenanceMismatch));
    let mut malformed = pair();
    malformed.binding.provenance_ref = store("molten-node-source-binding-v2-attestation");
    assert_eq!(check(&malformed, &reference('1')), Err(Issue::InvalidIdentity));
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn a_different_candidate_derivation_or_runtime_listing_is_rejected() {
    let mut candidate = pair();
    candidate.manifest.executable_ref = reference('5');
    assert_eq!(check(&candidate, &reference('1')), Err(Issue::CandidateMismatch));
    let mut derivation = pair();
    derivation.manifest.derivation_ref = reference('5');
    assert_eq!(check(&derivation, &reference('1')), Err(Issue::DerivationMismatch));
    let mut listing = pair();
    listing.runtime.paths[0].nar_ref = reference('5');
    assert_eq!(check(&listing, &reference('1')), Err(Issue::RuntimeListingMismatch));
    let mut unattested = pair();
    unattested.runtime.graphs[0].paths.push(store("zz-unattested"));
    assert_eq!(check(&unattested, &reference('1')), Err(Issue::RuntimeListingMismatch));
    let mut drv = pair();
    drv.manifest.derivation = store("rust_molten");
    assert_eq!(check(&drv, &reference('1')), Err(Issue::InvalidPath));
    let mut retired = pair();
    retired.binding.producer_profile = "molten-nix-source-binding-v1".into();
    assert_eq!(check(&retired, &reference('1')), Err(Issue::UnsupportedProducer));
}
