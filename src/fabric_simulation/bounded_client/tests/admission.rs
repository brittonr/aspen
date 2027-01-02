use super::*;

// r[verify molten.chaoscontrol_client.bounded_input]
#[test]
fn canonical_input_round_trips_and_rejects_invalid_boundaries() {
    let (input, _) = fixture();
    let bytes = crate::codec::canonical_bytes(&input_value(&input)).expect("pack");
    assert_eq!(decode_input(&bytes).expect("decode"), input);
    assert!(decode_input(&vec![0; MAX_CLIENT_INPUT_BYTES + 1]).is_err());
    let mut wrong = input.clone();
    wrong.steps.swap(0, 4);
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.schema = "v999".to_string();
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.participants.pop();
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.max_payload_bytes = 1;
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.recovery_ticks = MAX_RECOVERY_TICKS + 1;
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.steps[1].request_ref = wrong.steps[0].request_ref.clone();
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.submit_request_ref = reference("substitution");
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.command_ref = reference("different-command");
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.max_event_loop_iterations = 0;
    assert!(wrong.validate().is_err());
    wrong = input.clone();
    wrong.child_timeout_seconds = 0;
    assert!(wrong.validate().is_err());
    assert!(Input::native(0, SemanticControl::Healthy).is_err());
    for length in 1..=u32::try_from(CLIENT_PHASES.len()).expect("phase count") {
        assert!(input.valid_prefix(length).expect("prefix").validate().is_ok());
    }
    assert!(input.valid_prefix(0).is_err());
    assert!(input.valid_prefix(u32::MAX).is_err());
}

// r[verify molten.chaoscontrol_client.bounded_input]
#[test]
fn canonical_phase_requests_reject_arbitrary_and_swapped_valid_refs() {
    let (input, _) = fixture();
    for (index, replacement) in input.steps.iter().cycle().skip(1).take(input.steps.len()).enumerate() {
        let mut substituted = input.clone();
        substituted.steps[index].request_ref = reference("otherwise-valid-phase-substitution");
        assert!(substituted.validate().is_err());
        let bytes = crate::codec::canonical_bytes(&input_value(&substituted)).expect("pack substitution");
        assert!(decode_input(&bytes).is_err());
        let mut swapped = input.clone();
        swapped.steps[index].request_ref = replacement.request_ref.clone();
        assert!(swapped.validate().is_err());
    }
}

// r[verify molten.chaoscontrol_client.bounded_input]
#[test]
fn reduction_retains_original_and_only_valid_failure_preserving_prefixes() {
    let input = Input::native(4, SemanticControl::DuplicateApplication).expect("input");
    let reduced = reduce_valid_prefix(&input, APPLY_ONCE_PROPERTY, |candidate, property| {
        assert_eq!(property, APPLY_ONCE_PROPERTY);
        candidate.validate()?;
        Ok(candidate.steps.len() >= 3)
    })
    .expect("reduce");
    assert_eq!(reduced.original, input);
    assert_eq!(reduced.prefix.steps.len(), 3);
    assert!(reduced_value(&reduced).is_ok());
    assert!(reduce_valid_prefix(&input, APPLY_ONCE_PROPERTY, |_, _| Ok(false)).is_err());
}

// r[verify molten.chaoscontrol_client.guest_boundary]
#[test]
fn guest_handoff_rejects_smp_and_unavailable_dependency_identities() {
    let dependencies = GuestDependencies {
        vcpus_per_guest: 2,
        source_revision: "unavailable".to_string(),
        source_ref: reference("source"),
        binary_ref: None,
        image_ref: None,
        kernel_ref: None,
        dependency_closure_ref: None,
        adapter_ref: reference("adapter"),
        oracle_ref: reference("oracle"),
        workload_schema_ref: reference("schema"),
        property_catalog_ref: reference("properties"),
        generator_ref: reference("generator"),
    };
    let blockers = guest_dependency_blockers(&dependencies);
    assert!(blockers.iter().any(|blocker| blocker.contains("vCPU")));
    assert!(blockers.iter().any(|blocker| blocker.contains("dependency closure")));
    let complete = GuestDependencies {
        vcpus_per_guest: 1,
        source_revision: "1".repeat(40),
        binary_ref: Some(reference("binary")),
        image_ref: Some(reference("image")),
        kernel_ref: Some(reference("kernel")),
        dependency_closure_ref: Some(reference("closure")),
        ..dependencies
    };
    assert!(guest_dependency_blockers(&complete).is_empty());
}

const SIGNING_SEED: [u8; 32] = [7; 32];
const KERNEL_REVISION: &str = "df559e43f8493c0103591417be5120400ebfbd7e";

fn artifact(path: &str, label: crate::codec::FieldLabel<'_>) -> GuestArtifact {
    GuestArtifact {
        path: path.to_string(),
        blake3: reference(label.0),
        bytes: 4_096,
    }
}

fn manifest() -> GuestClosureManifest {
    GuestClosureManifest {
        schema: GUEST_CLOSURE_SCHEMA.to_string(),
        profile: GUEST_PROFILE.to_string(),
        vcpus_per_guest: GUEST_VCPUS,
        source_revision: "a".repeat(40),
        source_ref: reference("source"),
        entry_test: GUEST_ENTRY_TEST.to_string(),
        binary: artifact("bin/molten-guest-node", crate::codec::FieldLabel("binary")),
        image: artifact("image/molten-guest.cpio", crate::codec::FieldLabel("image")),
        closure: artifact("closure/store-paths.json", crate::codec::FieldLabel("closure")),
        closure_paths: 4,
        signing_profile: GUEST_SIGNING_PROFILE.to_string(),
        non_claims: GUEST_NON_CLAIMS.iter().map(|claim| (*claim).to_string()).collect(),
    }
}

/// Sign `manifest` with the fixture key: (manifest bytes, public key hex, signature hex).
fn signed(manifest: &GuestClosureManifest) -> (Vec<u8>, String, String) {
    use ed25519_dalek::Signer;
    let key = ed25519_dalek::SigningKey::from_bytes(&SIGNING_SEED);
    let bytes = serde_json::to_vec(manifest).expect("manifest JSON");
    let signature = key.sign(&bytes);
    (bytes, hex::encode(key.verifying_key().to_bytes()), hex::encode(signature.to_bytes()))
}

fn kernel() -> GuestKernelBinding {
    GuestKernelBinding {
        schema: GUEST_KERNEL_SCHEMA.to_string(),
        chaoscontrol_revision: KERNEL_REVISION.to_string(),
        attribute: GUEST_KERNEL_ATTRIBUTE.to_string(),
        kernel: artifact("vmlinux", crate::codec::FieldLabel("kernel")),
    }
}

fn verify_error(manifest: &GuestClosureManifest) -> String {
    let (bytes, public_key, signature) = signed(manifest);
    verify_guest_closure(&bytes, GuestClosureSignature {
        public_key_hex: &public_key,
        signature_hex: &signature,
    })
    .expect_err("manifest must deny")
    .to_string()
}

// r[verify molten.chaoscontrol_client.guest_boundary]
#[test]
fn signed_guest_profile_fills_every_dependency_identity() {
    let (bytes, public_key, signature) = signed(&manifest());
    let verified = verify_guest_closure(&bytes, GuestClosureSignature {
        public_key_hex: &public_key,
        signature_hex: &signature,
    })
    .expect("verified manifest");
    let kernel_bytes = serde_json::to_vec(&kernel()).expect("kernel JSON");
    let kernel = decode_guest_kernel(&kernel_bytes).expect("kernel binding");
    let dependencies = guest_dependencies(&verified, &kernel, guest_source_bindings().expect("source bindings"));
    assert_eq!(dependencies.binary_ref.as_deref(), Some(reference("binary").as_str()));
    assert_eq!(dependencies.kernel_ref.as_deref(), Some(reference("kernel").as_str()));
    assert!(guest_dependency_blockers(&dependencies).is_empty());
    let unavailable = GuestDependencies {
        source_revision: "unavailable".to_string(),
        ..dependencies
    };
    assert_eq!(guest_dependency_blockers(&unavailable), vec!["immutable source revision unavailable".to_string()]);
}

// r[verify molten.chaoscontrol_client.guest_boundary]
#[test]
fn guest_manifest_signature_denies_tamper_wrong_key_and_malformed_encodings() {
    let (bytes, public_key, signature) = signed(&manifest());
    let mut tampered = bytes.clone();
    let position = tampered.iter().position(|byte| *byte == b'4').expect("a digit in the manifest");
    tampered[position] = b'5';
    let valid_sig = GuestClosureSignature {
        public_key_hex: &public_key,
        signature_hex: &signature,
    };
    let denied = verify_guest_closure(&tampered, valid_sig).expect_err("tampered manifest");
    assert!(denied.to_string().contains("does not verify"));
    let other = hex::encode(ed25519_dalek::SigningKey::from_bytes(&[9; 32]).verifying_key().to_bytes());
    assert!(
        verify_guest_closure(&bytes, GuestClosureSignature {
            public_key_hex: &other,
            signature_hex: &signature,
        })
        .is_err()
    );
    assert!(
        verify_guest_closure(&bytes, GuestClosureSignature {
            public_key_hex: "zz",
            signature_hex: &signature,
        })
        .expect_err("hex")
        .to_string()
        .contains("hexadecimal")
    );
    assert!(
        verify_guest_closure(&bytes, GuestClosureSignature {
            public_key_hex: &public_key,
            signature_hex: &signature[2..],
        })
        .is_err()
    );
    let oversize = vec![b' '; MAX_GUEST_MANIFEST_BYTES + 1];
    assert!(verify_guest_closure(&oversize, valid_sig).is_err());
}

// r[verify molten.chaoscontrol_client.guest_boundary]
#[test]
fn signed_guest_manifest_still_denies_unsupported_profiles_and_artifacts() {
    let mut changed = manifest();
    changed.profile = "chaoscontrol-smp-guest-v1".to_string();
    assert!(verify_error(&changed).contains("unsupported"));
    changed = manifest();
    changed.entry_test = "fabric_consistency::raft::live_process::distinct_replica_child".to_string();
    assert!(verify_error(&changed).contains("unsupported"));
    changed = manifest();
    changed.non_claims.retain(|claim| claim != "production-trust");
    assert!(verify_error(&changed).contains("non-claim"));
    changed = manifest();
    changed.closure_paths = 0;
    assert!(verify_error(&changed).contains("empty"));
    for path in ["/nix/store/binary", "bin/../molten", "", "bin//molten"] {
        changed = manifest();
        changed.binary.path = path.to_string();
        assert!(verify_error(&changed).contains("package-relative"), "{path}");
    }
    changed = manifest();
    changed.image.blake3 = "sha256:00".to_string();
    let error = verify_error(&changed);
    assert!(
        !error.contains("does not verify"),
        "a signed manifest with a non-BLAKE3 ref denies by content: {error}"
    );
}

// r[verify molten.chaoscontrol_client.guest_boundary]
#[test]
fn guest_kernel_binding_requires_the_chaoscontrol_artifact_and_revision() {
    let mut binding = kernel();
    binding.chaoscontrol_revision = "main".to_string();
    let bytes = serde_json::to_vec(&binding).expect("kernel JSON");
    assert!(decode_guest_kernel(&bytes).expect_err("mutable revision").to_string().contains("immutable"));
    binding = kernel();
    binding.attribute = "vmlinux".to_string();
    let bytes = serde_json::to_vec(&binding).expect("kernel JSON");
    assert!(decode_guest_kernel(&bytes).expect_err("attribute").to_string().contains("attribute"));
    assert!(decode_guest_kernel(b"{\"schema\":1}").is_err());
}

#[test]
fn guest_source_bindings_are_distinct_content_identities() {
    let bindings = guest_source_bindings().expect("source bindings");
    let references = [
        &bindings.adapter_ref,
        &bindings.oracle_ref,
        &bindings.workload_schema_ref,
        &bindings.property_catalog_ref,
        &bindings.generator_ref,
    ];
    for reference in references {
        crate::codec::validate_content_ref(reference).expect("content ref");
    }
    let distinct = references.into_iter().collect::<std::collections::BTreeSet<_>>();
    assert_eq!(distinct.len(), 5);
}
