//! Runtime-output admission and approval-host attestation verification over real retained bytes.

use super::store::Store;

fn verify(fixture: &super::split_fixture::Pair, rebuild: bool) -> crate::failures::Result<super::VerificationEvidence> {
    super::attestation::verify_with(
        &fixture.store,
        std::path::Path::new(super::split_fixture::RUNTIME),
        std::path::Path::new(super::split_fixture::ATTESTATION),
        rebuild,
    )
}

fn denial(result: crate::failures::Result<super::VerificationEvidence>) -> String {
    format!("{:?}", result.err().expect("attestation verification denies"))
}

fn runtime_closure(
    fixture: &super::split_fixture::Pair,
    extra: &[&str],
) -> crate::failures::Result<molten_core::startup_binding::closure::Closure> {
    let runtime = std::path::Path::new(super::split_fixture::RUNTIME);
    let output = fixture.store.open(runtime)?;
    let mut actual = fixture.store.authenticate(runtime)?;
    actual.extend(extra.iter().map(|path| (*path).to_string()));
    super::admission::runtime_closure(&output, runtime, &molten_core::startup_binding::closure::RUNTIME, &actual)
}

// r[verify molten.startup_binding.runtime_closure]
// r[verify molten.startup_binding.guest_admission]
#[test]
fn runtime_output_measures_only_its_listing_and_refuses_unlisted_references() {
    let fixture = super::split_fixture::pair("source-runtime-closure");
    let measured = runtime_closure(&fixture, &[]).expect("exact runtime closure admits");
    assert_eq!(measured.paths.iter().map(|entry| entry.path.as_str()).collect::<Vec<_>>(), [
        super::split_fixture::CANDIDATE,
        super::split_fixture::GLIBC,
    ]);
    super::closure::measure(&fixture.store, &measured).expect("runtime NAR identities match");
    let omitted =
        format!("{:?}", runtime_closure(&fixture, &[super::split_fixture::LOADED]).expect_err("omitted loaded path"));
    assert!(omitted.contains("UnlistedReference"), "{omitted}");
    let attestation = format!(
        "{:?}",
        runtime_closure(&fixture, &[super::split_fixture::ATTESTATION]).expect_err("attestation reference")
    );
    assert!(attestation.contains("UnlistedReference"), "{attestation}");
    let derivation = format!("{:?}", runtime_closure(&fixture, &[super::split_fixture::DERIVATION]).expect_err("drv"));
    assert!(derivation.contains("DerivationPath"), "{derivation}");
}

// r[verify molten.startup_binding.runtime_profile]
#[test]
fn runtime_output_requires_a_v2_profile_and_a_provenance_ref() {
    let fixture = super::split_fixture::pair("source-runtime-binding");
    let output = fixture.store.open(std::path::Path::new(super::split_fixture::RUNTIME)).expect("runtime output");
    let (binding, _, profile) = super::admission::read_retained(&output).expect("v2 runtime binding admits");
    assert_eq!(profile, &molten_core::startup_binding::closure::RUNTIME);
    assert!(binding.provenance_ref.starts_with("blake3:"));
    let binding_path = fixture.runtime().join("binding.json");
    for retired in ["molten-nix-source-binding-v1", "molten-nix-guest-runtime-binding-v1"] {
        fixture.edit_json(binding_path.clone(), |value| value["producer_profile"] = retired.into());
        let error = format!("{:?}", super::admission::read_retained(&output).expect_err("retired profile"));
        assert!(error.contains("UnsupportedProducer"), "{error}");
    }
    fixture.edit_json(binding_path, |value| {
        value["producer_profile"] = molten_core::startup_binding::PRODUCER_PROFILE.into();
        value.as_object_mut().expect("binding object").remove("provenance_ref");
    });
    let error = format!("{:?}", super::admission::read_retained(&output).expect_err("missing provenance_ref"));
    assert!(error.contains("provenance_ref"), "{error}");
}

// r[verify molten.startup_binding.validation_record]
#[test]
fn validation_record_names_the_producer_profile_and_provenance_ref() {
    let fixture = super::split_fixture::pair("source-validation-record");
    let output = fixture.store.open(std::path::Path::new(super::split_fixture::RUNTIME)).expect("runtime output");
    let (binding, binding_ref, _) = super::admission::read_retained(&output).expect("binding");
    let gate = crate::codec::string("gate");
    let accepted = super::admission::accepted(
        &binding,
        super::admission::AcceptedRefs {
            binding_ref,
            gate_ref: "gate-ref".into(),
        },
        gate,
        "executing-ref",
    )
    .expect("validation record");
    let text = format!("{:?}", accepted.validation_value);
    for field in [
        "node-source-binding-validation-v2",
        molten_core::startup_binding::PRODUCER_PROFILE,
    ] {
        assert!(text.contains(field), "{text}");
    }
    assert!(text.contains(&binding.provenance_ref), "{text}");
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn approval_host_accepts_a_good_pair_and_records_the_rebuild() {
    let mut fixture = super::split_fixture::pair("source-attestation-good");
    let verified = verify(&fixture, false).expect("good pair verifies");
    assert!(format!("{:?}", verified.verification_value).contains("not-rebuilt"));
    let rebuilt = verify(&fixture, true).expect("reproducible rebuild verifies");
    assert!(format!("{:?}", rebuilt.verification_value).contains("rebuilt-bit-identical"));
    assert_ne!(verified.verification_ref, rebuilt.verification_ref);
    fixture.store.rebuild_matches = false;
    assert!(denial(verify(&fixture, true)).contains("differs from the registered output"));
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn approval_host_rejects_a_mismatched_provenance_ref() {
    let fixture = super::split_fixture::pair("source-attestation-provenance");
    let other = crate::codec::content_ref_from_bytes(b"other build closure");
    fixture.edit_json(fixture.runtime().join("binding.json"), |value| value["provenance_ref"] = other.into());
    assert!(denial(verify(&fixture, false)).contains("ProvenanceMismatch"));
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn approval_host_rejects_a_tampered_build_closure_entry() {
    let fixture = super::split_fixture::pair("source-attestation-tampered-entry");
    fixture.edit_json(fixture.attestation().join("build-closure"), |value| {
        value["paths"][0]["nar_ref"] = crate::codec::content_ref_from_bytes(b"tampered").into();
    });
    assert!(denial(verify(&fixture, false)).contains("ProvenanceMismatch"));
    let mut store_copy = super::split_fixture::pair("source-attestation-tampered-store");
    let tampered = crate::codec::content_ref_from_bytes(b"tampered store copy");
    store_copy.store.nar.insert(super::split_fixture::DERIVATION.into(), tampered);
    assert!(denial(verify(&store_copy, false)).contains("NAR identity mismatch"));
}

// r[verify molten.startup_binding.attestation_verification]
#[test]
fn approval_host_rejects_an_unsigned_attestation_or_a_runtime_output_naming_it() {
    let mut unsigned = super::split_fixture::pair("source-attestation-unsigned");
    unsigned.store.closures.remove(std::path::Path::new(super::split_fixture::ATTESTATION));
    assert!(denial(verify(&unsigned, false)).contains("no signature"));
    let mut naming = super::split_fixture::pair("source-attestation-referenced");
    naming
        .store
        .closures
        .get_mut(std::path::Path::new(super::split_fixture::RUNTIME))
        .expect("runtime closure")
        .push(super::split_fixture::ATTESTATION.into());
    assert!(denial(verify(&naming, false)).contains("UnlistedReference"));
}
