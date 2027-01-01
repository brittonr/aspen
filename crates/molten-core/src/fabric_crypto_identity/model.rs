#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;
mod schemas {
    pub const CRYPTO_ADAPTER_PROFILE_SCHEMA: &str = "molten.crypto-identity.adapter-profile.v1";
    pub const OPAQUE_KEY_HANDLE_SCHEMA: &str = "molten.crypto-identity.opaque-key-handle.v1";
    pub const SIGNATURE_DOMAIN_SCHEMA: &str = "molten.crypto-identity.signature-domain.v1";
    pub const CRYPTO_OPERATION_SCHEMA: &str = "molten.crypto-identity.operation.v1";
    pub const CRYPTO_OUTCOME_SCHEMA: &str = "molten.crypto-identity.outcome.v1";
    pub const CRYPTO_ROTATION_SCHEMA: &str = "molten.crypto-identity.rotation.v1";
    pub const CRYPTO_STATUS_SCHEMA: &str = "molten.crypto-identity.status.v1";
    /// Public key status that also binds the opaque handle reference of the resolved key
    /// generation.
    pub const CRYPTO_STATUS_HANDLE_SCHEMA: &str = "molten.crypto-identity.status.v2";

    pub const MAX_CRYPTO_TEXT_BYTES: usize = 256;
    pub const MAX_CRYPTO_COLLECTION_ITEMS: usize = 256;
    pub const MAX_SIGNATURE_BYTES: u64 = 1_024;
}
mod claims {
    const REQUIRED_NON_CLAIM_COUNT: usize = 6;
    pub(crate) const ADJACENT_PAIR_WIDTH: usize = 2;

    pub const REQUIRED_CRYPTO_NON_CLAIMS: [CryptoNonClaim; REQUIRED_NON_CLAIM_COUNT] = [
        CryptoNonClaim::NoCapabilityAuthority,
        CryptoNonClaim::NoMembership,
        CryptoNonClaim::NoProvenance,
        CryptoNonClaim::NoPayloadCorrectness,
        CryptoNonClaim::NoBackendAvailability,
        CryptoNonClaim::NoAlgorithmAgility,
    ];

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum CryptoNonClaim {
        NoCapabilityAuthority,
        NoMembership,
        NoProvenance,
        NoPayloadCorrectness,
        NoBackendAvailability,
        NoAlgorithmAgility,
    }

    impl CryptoNonClaim {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::NoCapabilityAuthority => "verified-signature-does-not-grant-capability-authority",
                Self::NoMembership => "public-identity-does-not-grant-membership",
                Self::NoProvenance => "signature-alone-does-not-prove-provenance",
                Self::NoPayloadCorrectness => "signature-does-not-prove-payload-correctness",
                Self::NoBackendAvailability => "profile-does-not-guarantee-backend-availability",
                Self::NoAlgorithmAgility => "profile-does-not-imply-algorithm-agility",
            }
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CryptoProfileClass {
    Production,
    FixtureSimulation,
}

impl CryptoProfileClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::FixtureSimulation => "fixture-simulation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CryptoAlgorithm {
    Ed25519Iroh,
    Blake3Fixture,
}

impl CryptoAlgorithm {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ed25519Iroh => "ed25519-iroh-v1",
            Self::Blake3Fixture => "blake3-local-fixture-v1",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum KeyBackendClass {
    CapabilityFile,
    ManagedSecret,
    Tpm2Sealed,
    InMemoryFixture,
}

impl KeyBackendClass {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CapabilityFile => "capability-file",
            Self::ManagedSecret => "managed-secret",
            Self::Tpm2Sealed => "tpm2-sealed",
            Self::InMemoryFixture => "in-memory-fixture",
        }
    }

    pub const fn is_production_eligible(self) -> bool {
        matches!(self, Self::CapabilityFile | Self::ManagedSecret | Self::Tpm2Sealed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum KeyPurpose {
    TransportEndpoint,
    FederationOrigin,
    Delegation,
    EvidenceSigning,
    Authority,
}

impl KeyPurpose {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TransportEndpoint => "transport-endpoint",
            Self::FederationOrigin => "federation-origin",
            Self::Delegation => "delegation",
            Self::EvidenceSigning => "evidence-signing",
            Self::Authority => "authority",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CryptoAdapterProfile {
    pub schema: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub class: CryptoProfileClass,
    pub algorithm: CryptoAlgorithm,
    pub backend_classes: Vec<KeyBackendClass>,
    pub allowed_purposes: Vec<KeyPurpose>,
    pub entropy_profile_ref: Option<String>,
    pub domain_version: String,
    pub allow_key_sharing: bool,
    pub sharing_policy_ref: Option<String>,
    pub max_signature_bytes: u64,
    pub non_claims: Vec<CryptoNonClaim>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum KeyCurrentness {
    Current,
    Overlap,
    Superseded,
    Revoked,
}

impl KeyCurrentness {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Overlap => "overlap",
            Self::Superseded => "superseded",
            Self::Revoked => "revoked",
        }
    }

    /// Only the current generation may sign; an overlapping key is verification-only.
    // r[impl molten.crypto_identity.overlap_verification_only]
    pub const fn permits_signing(self) -> bool {
        matches!(self, Self::Current)
    }

    /// The current generation and a verification-only overlap key may verify signatures.
    pub const fn permits_verification(self) -> bool {
        matches!(self, Self::Current | Self::Overlap)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum AdapterPermissionStatus {
    Restricted,
    Unsafe,
    Unsupported,
}

impl AdapterPermissionStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Restricted => "restricted-owner-only",
            Self::Unsafe => "unsafe-shared",
            Self::Unsupported => "unsupported",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CryptoIdentityIssue {
    SchemaMismatch(&'static str),
    EmptyField(&'static str),
    MalformedToken(&'static str),
    MalformedRef(&'static str),
    CollectionLimitExceeded(&'static str),
    DuplicateValue(&'static str),
    MissingNonClaim(&'static str),
    UnsupportedProductionAlgorithm,
    FixtureProfileDeniedInProduction,
    FixtureBackendDeniedInProduction,
    MissingEntropyProfile,
    KeySharingPolicyRequired,
    UnsupportedPurpose(KeyPurpose),
    UnsupportedBackend(KeyBackendClass),
    ZeroGeneration,
    GenerationNotAdvanced,
    ProfileMismatch,
    PurposeMismatch,
    DomainVersionMismatch,
    PayloadSchemaMismatch,
    PayloadRefMismatch,
    SignerPublicRefMismatch,
    VerifierContextMismatch,
    HandleNotCurrent(KeyCurrentness),
    HandleGenerationStale { expected: u64, actual: u64 },
    HandleRefStale,
    SecretMaterialExposed,
    SignatureTooLarge { actual: u64, maximum: u64 },
    SignatureMalformed,
    CryptographicVerificationFailed,
    BackendUnavailable,
    UnsafePermissions,
    RotationPolicyMismatch,
    RevocationEvidenceRequired,
    DiagnosticSecretLeak,
}

pub(crate) fn required_non_claim_issues(claims: &[CryptoNonClaim]) -> Vec<CryptoIdentityIssue> {
    let mut issues = Vec::new();
    if claims.len() > MAX_CRYPTO_COLLECTION_ITEMS {
        issues.push(CryptoIdentityIssue::CollectionLimitExceeded("crypto-non-claims"));
    }
    let supplied = claims.iter().copied().collect::<alloc::collections::BTreeSet<_>>();
    if supplied.len() != claims.len() {
        issues.push(CryptoIdentityIssue::DuplicateValue("crypto-non-claim"));
    }
    issues.extend(
        REQUIRED_CRYPTO_NON_CLAIMS
            .into_iter()
            .filter(|required| !supplied.contains(required))
            .map(|required| CryptoIdentityIssue::MissingNonClaim(required.as_str())),
    );
    issues
}

pub use claims::*;
pub use schemas::*;
