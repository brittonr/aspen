fn sample() -> crate::fixture::DeniedReport {
    crate::fixture::DeniedReport {
        name: "molten-abi-memory-limit".into(),
        artifact: molten_preserves_shell::content_ref_from_bytes(b"artifact"),
        profile: molten_preserves_shell::content_ref_from_bytes(b"profile"),
        evidence: molten_preserves_shell::content_ref_from_bytes(b"evidence"),
        actor: "actor".into(),
        generation: 7,
        authority: molten_preserves_shell::content_ref_from_bytes(b"authority"),
        resource: molten_preserves_shell::content_ref_from_bytes(b"resource"),
        blockers: vec![crate::admission::Blocker::Module(
            "explicit bounded MVP memory maximum required".into(),
        )],
        passed: true,
    }
}

fn root() -> (tempfile::TempDir, cap_std::fs::Dir) {
    let temporary = tempfile::tempdir().unwrap();
    let root = cap_std::fs::Dir::open_ambient_dir(temporary.path(), cap_std::ambient_authority()).unwrap();
    (temporary, root)
}

fn store(root: &cap_std::fs::Dir, value: &preserves::IOValue) -> String {
    root.write("receipt", molten_preserves_shell::canonical_bytes(value).unwrap()).unwrap();
    molten_preserves_shell::canonical_hash(value).unwrap()
}

#[test]
fn readback_binds_identity_profile_record_kind_and_canonical_encoding() {
    let (_temporary, root) = root();
    let report = sample();
    let value = super::denial_value(&report, None);
    let identity = store(&root, &value);
    let profiles = [report.profile.as_str()];
    let expected = || super::Expected {
        kind: super::Kind::AdmissionDenial,
        receipt: &identity,
        profiles: &profiles,
    };
    let path = std::path::Path::new("receipt");
    drop(super::readback(&root, path, expected()).unwrap());
    assert!(
        super::readback(&root, path, super::Expected {
            receipt: "wrong",
            ..expected()
        })
        .is_err()
    );
    assert!(
        super::readback(&root, path, super::Expected {
            profiles: &["different"],
            ..expected()
        })
        .is_err()
    );
    assert!(
        super::readback(&root, path, super::Expected {
            kind: super::Kind::Execution,
            ..expected()
        })
        .is_err()
    );
    let mut bytes = molten_preserves_shell::canonical_bytes(&value).unwrap();
    bytes.push(0);
    root.write("receipt", bytes).unwrap();
    assert!(super::readback(&root, path, expected()).is_err());
}

// r[verify molten.spacewasm_core.nonclaims]
#[test]
fn passing_fixture_readback_reports_promotion_blocker() {
    let (_temporary, root) = root();
    let report = sample();
    let identity = store(&root, &super::denial_value(&report, None));
    let readback = super::readback(&root, std::path::Path::new("receipt"), super::Expected {
        kind: super::Kind::AdmissionDenial,
        receipt: &identity,
        profiles: &[&report.profile],
    })
    .unwrap();
    let display = readback.render();
    assert!(display.lines().any(|line| line == "Profile: spacewasm-core-mvp-pilot"));
    assert!(display.lines().any(|line| line == "Status: passed"));
    assert!(display.lines().any(|line| line == "Production evidence: false"));
    assert!(display.lines().any(|line| line.starts_with("Promotion blocker: ")));
}

#[test]
fn matching_receipt_hash_cannot_authorize_production_overclaim() {
    let (_temporary, root) = root();
    let report = sample();
    let value = super::denial_value(&report, None);
    let mut fields: Vec<_> =
        molten_preserves_shell::simple_record_fields(&value, "molten-spacewasm-fixture-admission-status-v1", 15)
            .unwrap()
            .fields_iter()
            .map(molten_preserves_shell::value_to_iovalue)
            .collect();
    fields[13] = molten_preserves_shell::bool_value(true);
    let overclaim = molten_preserves_shell::record("molten-spacewasm-fixture-admission-status-v1", fields);
    let identity = store(&root, &overclaim);
    assert!(
        super::readback(&root, std::path::Path::new("receipt"), super::Expected {
            kind: super::Kind::AdmissionDenial,
            receipt: &identity,
            profiles: &[&report.profile],
        })
        .is_err()
    );
}

#[test]
fn readback_refuses_ambient_paths_and_oversized_receipts() {
    let (temporary, root) = root();
    let report = sample();
    let profiles = [report.profile.as_str()];
    let identity = store(&root, &super::denial_value(&report, None));
    root.create_dir("inside").unwrap();
    let child = root.open_dir("inside").unwrap();
    let expected = || super::Expected {
        kind: super::Kind::AdmissionDenial,
        receipt: &identity,
        profiles: &profiles,
    };
    for path in [std::path::PathBuf::from("../receipt"), temporary.path().join("receipt")] {
        assert!(super::readback(&child, &path, expected()).is_err());
    }
    let diagnostic = "x".repeat(1_048_576);
    let oversized = super::denial_value(&report, Some(&diagnostic));
    let oversized_ref = store(&root, &oversized);
    assert!(
        super::readback(&root, std::path::Path::new("receipt"), super::Expected {
            receipt: &oversized_ref,
            ..expected()
        })
        .is_err()
    );
}

#[test]
fn terminal_outcome_preserves_failure_phase_reason_and_cancel_schedule() {
    let failures = [
        crate::continuation::Failure::Trap("same".into()),
        crate::continuation::Failure::Uncertain("same".into()),
        crate::continuation::Failure::Cancelled("same".into()),
        crate::continuation::Failure::Denied("same".into()),
    ];
    let values: Vec<_> = failures
        .iter()
        .map(|failure| {
            let value = super::outcome(&crate::fixture::Outcome::Failed(failure.clone()));
            let packed = molten_preserves_shell::canonical_bytes(&value).unwrap();
            assert_eq!(molten_preserves_shell::parse_canonical_bytes(&packed).unwrap(), value);
            let fields = molten_preserves_shell::simple_record_fields(&value, "failed", 1).unwrap();
            assert_eq!(molten_preserves_shell::value_to_iovalue(&fields[0]), failure.value());
            value
        })
        .collect();
    for (index, left) in values.iter().enumerate() {
        for right in &values[index + 1..] {
            assert_ne!(left, right);
        }
    }
    assert_ne!(
        super::outcome(&crate::fixture::Outcome::ProofFailed(crate::continuation::Failure::Proof(
            "missing state".into()
        ))),
        values[0]
    );
    let cancel = |after_segments| {
        super::scenario(&crate::fixture::Scenario::Cancel {
            after_segments,
            reason: "operator request".into(),
        })
    };
    assert_ne!(cancel(0), cancel(1));
    let absent = crate::receipt::Output::Absent.value();
    let rejected = crate::receipt::Output::Rejected {
        bytes: vec![0xff],
        issue: "canonical-validation-failed".into(),
    }
    .value();
    let canonical = crate::receipt::Output::Canonical(
        molten_preserves_shell::canonical_bytes(&molten_preserves_shell::bool_value(false)).unwrap(),
    )
    .value();
    assert_ne!(absent, rejected);
    assert_ne!(canonical, rejected);
    assert_ne!(canonical, absent);
}
