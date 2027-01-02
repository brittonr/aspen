//! Registry pin validation over the shared valid fixture with reviewed `art` and `marble` pins.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

const ART_CHECKSUM: &str = "41e7ba0ded1ee3730fe4445fbdf4754756b2edd86617f19507c89d3b71383277";
const MARBLE_CHECKSUM: &str = "c00d04008994fed635a52323bbe1dd8c0947292183585ddf8f1090615fafc3c6";
const DRIFT_CHECKSUM: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

struct CatalogRowSpec<'a> {
    name: &'a str,
    version: &'a str,
    checksum: &'a str,
}

fn catalog_row(spec: CatalogRowSpec<'_>) -> RegistryDependencyExpectation {
    RegistryDependencyExpectation {
        manifest_dependency: spec.name.to_owned(),
        package_name: spec.name.to_owned(),
        package_version: spec.version.to_owned(),
        source_kind: SourceKind::CratesIo,
        source_coordinate: CRATES_IO_SOURCE_COORDINATE.to_owned(),
        checksum: spec.checksum.to_owned(),
        transport_policy: TransportPolicy::CratesIo,
        plane: DependencyPlane::Implementation,
        disposition: ReleaseDisposition::OptionalRuntime,
    }
}

fn catalog_observation(expectation: &RegistryDependencyExpectation) -> RegistryDependencyObservation {
    RegistryDependencyObservation {
        manifest_dependency: expectation.manifest_dependency.clone(),
        manifest_table: Some(plane_manifest_table(expectation.plane)),
        manifest_version_requirement: Some(format!("={}", expectation.package_version)),
        is_manifest_optional: expectation.disposition == ReleaseDisposition::OptionalRuntime,
        lock_package_version: Some(expectation.package_version.clone()),
        lock_source_coordinate: Some(expectation.source_coordinate.clone()),
        lock_checksum: Some(expectation.checksum.clone()),
    }
}

/// Valid input with the reviewed art and marble pins at indices 0 and 1.
fn marble_input() -> ReleaseDependencyInput {
    let art = catalog_row(CatalogRowSpec {
        name: "art",
        version: "1.0.0",
        checksum: ART_CHECKSUM,
    });
    let marble = catalog_row(CatalogRowSpec {
        name: "marble",
        version: "16.0.2",
        checksum: MARBLE_CHECKSUM,
    });
    let mut input = crate::provenance::tests::valid_input();
    input.registry_observations = vec![catalog_observation(&marble), catalog_observation(&art)];
    input.registry_dependencies = vec![art, marble];
    input
}

fn has_code(input: &ReleaseDependencyInput, code: DiagnosticCode) -> bool {
    validate_release_dependencies(input).diagnostics.iter().any(|item| item.code == code)
}

// r[verify aspen.marble_store.pinning]
#[test]
fn marble_and_art_pins_classify_onto_implementation_edges() {
    let report = validate_release_dependencies(&marble_input());

    assert_eq!(report.diagnostics, Vec::new());
    for (name, version, checksum) in [("art", "1.0.0", ART_CHECKSUM), ("marble", "16.0.2", MARBLE_CHECKSUM)] {
        let identity = format!("registry\t{name}\t{name}\t{version}\tCratesIo\t{CRATES_IO_SOURCE_COORDINATE}");
        let edge = format!("{identity}\t{checksum}\tCratesIo\tImplementation\tOptionalRuntime\n");
        assert!(report.canonical_material.contains(&edge), "missing implementation edge for {name}");
    }

    let mut reordered = marble_input();
    reordered.registry_dependencies.reverse();
    reordered.registry_observations.reverse();
    assert_eq!(validate_release_dependencies(&reordered).canonical_material, report.canonical_material);
}

#[test]
fn development_plane_pin_on_dev_dependencies_passes() {
    let mut input = marble_input();
    input.registry_dependencies[0].plane = DependencyPlane::Development;
    input.registry_dependencies[0].disposition = ReleaseDisposition::Development;
    input.registry_observations[1] = catalog_observation(&input.registry_dependencies[0]);

    let report = validate_release_dependencies(&input);
    assert_eq!(report.diagnostics, Vec::new());
    assert!(report.canonical_material.contains("\tDevelopment\tDevelopment\n"));
}

#[test]
fn floating_manifest_requirement_fails_closed() {
    for requirement in [Some("16.0.2"), Some("^16.0.2"), Some("=16.0.3"), None] {
        let mut input = marble_input();
        input.registry_observations[0].manifest_version_requirement = requirement.map(str::to_owned);
        assert!(has_code(&input, DiagnosticCode::FloatingVersion), "requirement {requirement:?} admitted");
    }
}

#[test]
fn manifest_table_outside_the_plane_fails_closed() {
    for table in [ManifestTable::DevDependencies, ManifestTable::BuildDependencies] {
        let mut input = marble_input();
        input.registry_observations[0].manifest_table = Some(table);
        assert!(has_code(&input, DiagnosticCode::PlaneDrift), "table {table:?} admitted");
    }

    let mut development = marble_input();
    development.registry_dependencies[1].plane = DependencyPlane::Development;
    development.registry_dependencies[1].disposition = ReleaseDisposition::Development;
    development.registry_observations[0].is_manifest_optional = false;
    assert!(has_code(&development, DiagnosticCode::PlaneDrift));
}

#[test]
fn absent_manifest_entry_and_optional_flag_drift_fail_closed() {
    let mut absent = marble_input();
    absent.registry_observations[0].manifest_table = None;
    assert!(has_code(&absent, DiagnosticCode::ManifestDrift));

    let mut required = marble_input();
    required.registry_observations[0].is_manifest_optional = false;
    assert!(has_code(&required, DiagnosticCode::ManifestDrift));

    let mut runtime = marble_input();
    runtime.registry_dependencies[1].disposition = ReleaseDisposition::Runtime;
    assert!(has_code(&runtime, DiagnosticCode::ManifestDrift));
}

#[test]
fn lock_version_source_and_checksum_drift_fail_closed() {
    let mut version = marble_input();
    version.registry_observations[0].lock_package_version = Some("16.0.3".to_owned());
    assert!(has_code(&version, DiagnosticCode::LockDrift));

    let mut source = marble_input();
    source.registry_observations[0].lock_source_coordinate = Some("registry+https://example.com/index".to_owned());
    assert!(has_code(&source, DiagnosticCode::LockDrift));

    let mut checksum = marble_input();
    checksum.registry_observations[0].lock_checksum = Some(DRIFT_CHECKSUM.to_owned());
    assert!(has_code(&checksum, DiagnosticCode::LockDrift));

    let mut unlocked = marble_input();
    unlocked.registry_observations[0].lock_checksum = None;
    assert!(has_code(&unlocked, DiagnosticCode::LockDrift));
}

#[test]
fn missing_catalog_observation_fails_closed() {
    let mut input = marble_input();
    input.registry_observations.remove(0);
    let report = validate_release_dependencies(&input);

    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.code == DiagnosticCode::MissingSourceRow && item.subject == "marble" })
    );
}

#[test]
fn malformed_checksum_fails_closed() {
    let uppercase = MARBLE_CHECKSUM.to_ascii_uppercase();
    for checksum in ["latest", &MARBLE_CHECKSUM[1..], uppercase.as_str()] {
        let mut input = marble_input();
        input.registry_dependencies[1].checksum = checksum.to_owned();
        input.registry_observations[0].lock_checksum = Some(checksum.to_owned());
        assert!(has_code(&input, DiagnosticCode::FloatingRevision), "checksum {checksum} admitted");
    }
}

#[test]
fn non_crates_io_source_or_plane_disposition_mismatch_fails_closed() {
    let mut transport = marble_input();
    transport.registry_dependencies[1].transport_policy = TransportPolicy::Https;
    assert!(has_code(&transport, DiagnosticCode::InvalidSourceRow));

    let mut kind = marble_input();
    kind.registry_dependencies[1].source_kind = SourceKind::Git;
    assert!(has_code(&kind, DiagnosticCode::InvalidSourceRow));

    let mut mismatch = marble_input();
    mismatch.registry_dependencies[1].disposition = ReleaseDisposition::Development;
    mismatch.registry_observations[0].is_manifest_optional = false;
    assert!(has_code(&mismatch, DiagnosticCode::InvalidSourceRow));
}

#[test]
fn duplicate_catalog_rows_observations_and_git_collisions_fail_closed() {
    let mut row = marble_input();
    row.registry_dependencies.push(row.registry_dependencies[1].clone());
    assert!(has_code(&row, DiagnosticCode::DuplicateDependency));

    let mut observation = marble_input();
    observation.registry_observations.push(observation.registry_observations[0].clone());
    assert!(has_code(&observation, DiagnosticCode::DuplicateDependency));

    let mut collision = marble_input();
    let git_name = collision.dependencies[0].manifest_dependency.clone();
    collision.registry_dependencies[1].manifest_dependency = git_name.clone();
    collision.registry_observations[0].manifest_dependency = git_name;
    let report = validate_release_dependencies(&collision);
    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.code == DiagnosticCode::DuplicateDependency && item.subject == "basalt" })
    );
}

#[test]
fn catalog_row_count_is_bounded() {
    let mut input = marble_input();
    let template = input.registry_dependencies[0].clone();
    input.registry_dependencies = (0..=MAX_REGISTRY_ROWS)
        .map(|index| {
            let mut row = template.clone();
            row.manifest_dependency = format!("registry-{index}");
            row
        })
        .collect();
    let report = validate_release_dependencies(&input);

    assert!(
        report
            .diagnostics
            .iter()
            .any(|item| { item.code == DiagnosticCode::BoundExceeded && item.subject == "registry dependency rows" })
    );
}
