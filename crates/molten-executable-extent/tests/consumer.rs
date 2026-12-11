//! Standalone integration tests for the extracted `molten-executable-extent` shell crate.

use molten_executable_extent::BundleSource;
use molten_executable_extent::CurrentAdmissionPort;

const BUNDLE: &str = include_str!("../../../tests/fixtures/executable-extent/executable-extent-bundle.valid.json");
const PRODUCER_RECEIPT: &str =
    include_str!("../../../tests/fixtures/executable-extent/executable-extent-producer-receipt.valid.json");
const CONSUMER_RECEIPT: &str =
    include_str!("../../../tests/fixtures/executable-extent/molten-executable-extent-consumer-receipt.valid.json");
const BUNDLE_LEAF: &str = "bundle-2f44f5eeb1d93cafc65dfdac36fb0d2020fed4466d074d331602422a8d411d81.json";
const PRODUCER_RECEIPT_LEAF: &str =
    "producer-receipt-82b1ccefdbe9080649c154e02410f53006cdf7ce541a3b93e653c1846aea526a.json";
const EXTENT_LEAF: &str = "extent-4598e001cd6e4c4fe4aa57bb055c11f1cbe10b3e0def42de0da8ec4036500f6c.bin";
const PAGE_BYTES: usize = 4_096;
const PAGE_BYTES_U64: u64 = 4_096;
const SOURCE_BYTE: u8 = 0x41;
const OTHER_SOURCE_BYTE: u8 = 0x42;

struct MemorySource {
    members: std::collections::BTreeMap<String, Vec<u8>>,
}

impl MemorySource {
    fn complete() -> Self {
        let members = std::collections::BTreeMap::from([
            (BUNDLE_LEAF.to_string(), BUNDLE.as_bytes().to_vec()),
            (PRODUCER_RECEIPT_LEAF.to_string(), PRODUCER_RECEIPT.as_bytes().to_vec()),
            (EXTENT_LEAF.to_string(), vec![SOURCE_BYTE; PAGE_BYTES]),
        ]);
        Self { members }
    }
}

impl BundleSource for MemorySource {
    fn read_leaf(&self, leaf: &str, maximum_bytes: usize) -> Result<Vec<u8>, molten_executable_extent::SourceError> {
        let bytes = self.members.get(leaf).ok_or_else(|| {
            molten_executable_extent::SourceError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "fixture member missing",
            ))
        })?;
        if bytes.len() > maximum_bytes {
            return Err(molten_executable_extent::SourceError::BoundExceeded);
        }
        Ok(bytes.clone())
    }
}

#[derive(Clone, Copy)]
struct FixedAdmission {
    facts: molten_core::executable_extent::ActivationFacts,
    available: bool,
}

impl CurrentAdmissionPort for FixedAdmission {
    fn observe(
        &self,
        _profile: &molten_core::executable_extent::ExtentCodeRootProfile,
    ) -> Result<molten_core::executable_extent::ActivationFacts, molten_executable_extent::AdmissionPortError> {
        if self.available {
            Ok(self.facts)
        } else {
            Err(molten_executable_extent::AdmissionPortError::ObservationUnavailable)
        }
    }
}

fn admitted() -> FixedAdmission {
    FixedAdmission {
        facts: molten_core::executable_extent::ActivationFacts {
            artifact_current: true,
            runtime_current: true,
            resources_available: true,
            policy_current: true,
            execution_authorized: true,
        },
        available: true,
    }
}

fn request() -> molten_executable_extent::ConsumerRequest {
    molten_executable_extent::ConsumerRequest {
        bundle_manifest_leaf: BUNDLE_LEAF.to_string(),
        producer_receipt_leaf: PRODUCER_RECEIPT_LEAF.to_string(),
        semantic_code: molten_core::executable_extent::SemanticCodeIdentity::from_bytes(
            *blake3::hash(b"molten-test-semantic-code-v1").as_bytes(),
        ),
        consumer: molten_core::executable_extent::ConsumerProfile {
            architecture: "x86_64".to_string(),
            abi: "linux-gnu".to_string(),
            endianness: executable_extent_core::Endianness::Little,
            page_size_bytes: PAGE_BYTES_U64,
            runtime_cohort: molten_core::executable_extent::RuntimeCohortIdentity::from_bytes(
                *blake3::hash(b"molten-test-runtime-cohort-v1").as_bytes(),
            ),
            policy: molten_core::executable_extent::PolicyIdentity::from_bytes(
                *blake3::hash(b"molten-test-executable-extent-policy-v1").as_bytes(),
            ),
        },
        extent_profile_required: true,
    }
}

#[test]
fn capability_root_admits_maps_remeasures_and_unmaps_exact_mantle_fixture() {
    let root = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("temporary capability root");
    root.write(BUNDLE_LEAF, BUNDLE.as_bytes()).expect("write bundle");
    root.write(PRODUCER_RECEIPT_LEAF, PRODUCER_RECEIPT.as_bytes()).expect("write producer receipt");
    root.write(EXTENT_LEAF, vec![SOURCE_BYTE; PAGE_BYTES]).expect("write extent");
    let source = molten_executable_extent::CapabilityBundleSource::new(&root);
    let outcome =
        molten_executable_extent::consume_bundle(&source, &admitted(), &request()).expect("admit exact bundle");
    let molten_executable_extent::ConsumeOutcome::Mapped(mapped) = outcome else {
        panic!("current authority must admit a live mapping");
    };
    let receipt = mapped.complete().expect("explicit teardown");
    assert_eq!(receipt.disposition, "mapped-and-unmapped");
    assert_eq!(receipt.mappings.len(), 1);
    assert_eq!(receipt.mappings[0].mapped_state, "executable-read-only");
    assert_eq!(receipt.mappings[0].final_state, "unmapped");
    assert_eq!(receipt.executable_extent_revision, molten_executable_extent::EXECUTABLE_EXTENT_REVISION);
    assert_eq!(receipt.mantle_producer_revision, molten_executable_extent::MANTLE_PRODUCER_REVISION);
    let fixture: molten_executable_extent::ConsumerReceipt =
        serde_json::from_str(CONSUMER_RECEIPT).expect("consumer fixture");
    assert_eq!(fixture, receipt);
}

#[test]
fn denies_inert_unavailable_remeasurement_and_unsafe_members() {
    let mut authority = admitted();
    authority.facts.execution_authorized = false;
    let outcome = molten_executable_extent::consume_bundle(&MemorySource::complete(), &authority, &request())
        .expect("inert outcome");
    let molten_executable_extent::ConsumeOutcome::Inert(receipt) = outcome else {
        panic!("denied extent must remain inert");
    };
    assert_eq!(receipt.disposition, "inert");
    assert_eq!(receipt.denial.as_deref(), Some("execution-unauthorized"));
    assert!(receipt.mappings.is_empty());

    let unavailable = FixedAdmission {
        facts: admitted().facts,
        available: false,
    };
    assert!(matches!(
        molten_executable_extent::consume_bundle(&MemorySource::complete(), &unavailable, &request()),
        Err(molten_executable_extent::ConsumeError::AdmissionPort(
            molten_executable_extent::AdmissionPortError::ObservationUnavailable
        ))
    ));

    let mut drift = MemorySource::complete();
    drift.members.insert(EXTENT_LEAF.to_string(), vec![OTHER_SOURCE_BYTE; PAGE_BYTES]);
    assert!(matches!(
        molten_executable_extent::consume_bundle(&drift, &admitted(), &request()),
        Err(molten_executable_extent::ConsumeError::ExtentRemeasurement)
    ));

    let root = cap_tempfile::tempdir(cap_tempfile::ambient_authority()).expect("temporary capability root");
    let source = molten_executable_extent::CapabilityBundleSource::new(&root);
    let mut traversal = request();
    traversal.bundle_manifest_leaf = "../bundle.json".to_string();
    assert!(matches!(
        molten_executable_extent::consume_bundle(&source, &admitted(), &traversal),
        Err(molten_executable_extent::ConsumeError::Source(molten_executable_extent::SourceError::InvalidLeaf))
    ));

    #[cfg(unix)]
    {
        use cap_std::fs::PermissionsExt;

        root.write("real.json", b"{}").expect("regular member");
        cap_fs_ext::DirExt::symlink(&*root, "real.json", "linked.json").expect("member symlink");
        assert!(source.read_leaf("linked.json", 16).is_err());

        root.write("shared.json", b"{}").expect("shared member");
        root.set_permissions("shared.json", cap_std::fs::Permissions::from_mode(0o666))
            .expect("world-writable mode");
        assert!(matches!(
            source.read_leaf("shared.json", 16),
            Err(molten_executable_extent::SourceError::UnsafeMember)
        ));
    }
}
