//! Shared valid release-dependency fixture and the validator's positive and negative cases.

#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod verdicts;

use super::*;

const BASALT_REVISION: &str = "89675cd4f585f837323c049e4a25f7b94c903038";
const EXECUTABLE_EXTENT_REVISION: &str = "025d9636f0161777710dac37b3c210ca0ad9483f";
const VALENCE_REVISION: &str = "5f1c2ba5072c6f9622fa59b1af20502985f569fd";
const OCTET_REVISION: &str = "4367300e10740ecc99ba4b2171ace561b4787327";
const DRIFT_REVISION: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const EVIDENCE_DIGEST: &str = "3abda77b5931c5ef6dcdde504f71dfce06f95d1d6c43f087cd35f8816147f7e2";
const ALTERNATE_EVIDENCE_DIGEST: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BASALT_SOURCE: &str = "https://github.com/OnixResearch/basalt.git";
const EXECUTABLE_EXTENT_SOURCE: &str = "rad://z37R1bP1kHcELs89RNbQRaqbCVKxB";
const VALENCE_SOURCE: &str = "https://github.com/OnixResearch/valence.git";
const ASPEN_SOURCE: &str = "https://github.com/OnixResearch/aspen.git";
const ARCHIVE_NON_CLAIM: &str = "dependency satisfaction does not prove upstream correctness or remote trust; dependency satisfaction does not prove downstream integration correctness or release eligibility";
const DISTRIBUTION_NON_CLAIM: &str =
    "this profile is not legal advice and does not prove compliance in every jurisdiction";

struct DependencySpec<'a> {
    manifest_dependency: &'a str,
    package_name: &'a str,
    package_version: &'a str,
    source: &'a str,
    revision: &'a str,
    nix_input: &'a str,
}

fn dependency(spec: DependencySpec<'_>) -> DependencyExpectation {
    DependencyExpectation {
        manifest_dependency: spec.manifest_dependency.to_owned(),
        package_name: spec.package_name.to_owned(),
        package_version: spec.package_version.to_owned(),
        source_kind: SourceKind::Git,
        source_coordinate: spec.source.to_owned(),
        immutable_revision: spec.revision.to_owned(),
        nix_input: spec.nix_input.to_owned(),
        transport_policy: TransportPolicy::Https,
        disposition: ReleaseDisposition::Runtime,
    }
}

fn observation(expectation: &DependencyExpectation) -> DependencyObservation {
    DependencyObservation {
        manifest_dependency: expectation.manifest_dependency.clone(),
        package_name: expectation.package_name.clone(),
        package_version: expectation.package_version.clone(),
        manifest_source_coordinate: Some(expectation.source_coordinate.clone()),
        manifest_revision: Some(expectation.immutable_revision.clone()),
        lock_source_coordinate: Some(expectation.source_coordinate.clone()),
        lock_revision: Some(expectation.immutable_revision.clone()),
        nix_input: expectation.nix_input.clone(),
        nix_revision: Some(expectation.immutable_revision.clone()),
    }
}

struct ReceiptSpec<'a> {
    id: &'a str,
    revision: &'a str,
}

fn receipt(spec: ReceiptSpec<'_>) -> ArchiveReceiptExpectation {
    ArchiveReceiptExpectation {
        id: spec.id.to_owned(),
        source_coordinate: VALENCE_SOURCE.to_owned(),
        source_revision: spec.revision.to_owned(),
        nix_input: format!("{}-src", spec.id),
        archive_path: "cairn/archive/reviewed-change".to_owned(),
        status: REQUIRED_ARCHIVE_STATUS.to_owned(),
        evidence_files: vec![EvidenceFileExpectation {
            relative_path: "cairn/archive/reviewed-change/tasks.md".to_owned(),
            blake3: EVIDENCE_DIGEST.to_owned(),
        }],
        non_claims: vec![ARCHIVE_NON_CLAIM.to_owned()],
    }
}

fn receipt_observation(receipt: &ArchiveReceiptExpectation) -> ArchiveReceiptObservation {
    ArchiveReceiptObservation {
        id: receipt.id.clone(),
        nix_revision: Some(receipt.source_revision.clone()),
        archive_present: true,
        evidence_files: receipt
            .evidence_files
            .iter()
            .map(|file| EvidenceFileObservation {
                relative_path: file.relative_path.clone(),
                blake3: Some(file.blake3.clone()),
            })
            .collect(),
    }
}

pub(super) fn valid_input() -> ReleaseDependencyInput {
    let basalt = dependency(DependencySpec {
        manifest_dependency: "basalt",
        package_name: "basalt",
        package_version: "0.1.0",
        source: BASALT_SOURCE,
        revision: BASALT_REVISION,
        nix_input: "basalt-src",
    });
    let valence = dependency(DependencySpec {
        manifest_dependency: "valence",
        package_name: REQUIRED_CANONICAL_VALENCE_PACKAGE,
        package_version: "0.1.0",
        source: VALENCE_SOURCE,
        revision: VALENCE_REVISION,
        nix_input: "valence-src",
    });
    let valence_receipt = receipt(ReceiptSpec {
        id: "valence-integrity",
        revision: VALENCE_REVISION,
    });
    let mut octet_receipt = receipt(ReceiptSpec {
        id: "octet-cutover",
        revision: OCTET_REVISION,
    });
    octet_receipt.source_coordinate = "https://github.com/OnixResearch/octet.git".to_owned();
    ReleaseDependencyInput {
        dependencies: vec![basalt.clone(), valence.clone()],
        observations: vec![observation(&valence), observation(&basalt)],
        registry_dependencies: Vec::new(),
        registry_observations: Vec::new(),
        resolved_package_identities: vec![
            ResolvedPackageIdentity {
                package_name: basalt.package_name.clone(),
                package_version: basalt.package_version.clone(),
                source_coordinate: basalt.source_coordinate.clone(),
                immutable_revision: basalt.immutable_revision.clone(),
            },
            ResolvedPackageIdentity {
                package_name: valence.package_name.clone(),
                package_version: valence.package_version.clone(),
                source_coordinate: valence.source_coordinate.clone(),
                immutable_revision: valence.immutable_revision.clone(),
            },
        ],
        unprofiled_git_dependencies: Vec::new(),
        canonical_valence: CanonicalValenceAuthority {
            source_coordinate: VALENCE_SOURCE.to_owned(),
            immutable_revision: VALENCE_REVISION.to_owned(),
        },
        archive_receipts: vec![valence_receipt.clone(), octet_receipt.clone()],
        archive_observations: vec![
            receipt_observation(&octet_receipt),
            receipt_observation(&valence_receipt),
        ],
        distribution: DistributionProfile {
            license: REQUIRED_AGPL_LICENSE.to_owned(),
            source_coordinate: ASPEN_SOURCE.to_owned(),
            source_revision: BASALT_REVISION.to_owned(),
            notice_artifacts: vec!["LICENSE".to_owned()],
            source_export_artifacts: vec!["Cargo.toml".to_owned()],
            non_claims: vec![DISTRIBUTION_NON_CLAIM.to_owned()],
        },
        distribution_observation: DistributionObservation {
            present_artifacts: alloc::collections::BTreeSet::from(["Cargo.toml".to_owned(), "LICENSE".to_owned()]),
        },
    }
}
