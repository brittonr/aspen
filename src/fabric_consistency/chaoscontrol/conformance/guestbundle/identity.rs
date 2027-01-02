//! Producer identities (execution, trust and source refs), retained-artifact checks, and the
//! expected measured Molten closure.

const EXECUTION_DOMAIN: &[u8] = b"chaoscontrol.guest-execution.v1\0";
pub(super) const TRUST_DOMAIN: &[u8] = b"chaoscontrol.campaign-experimental-trust.v1\0";

/// ChaosControl's `canonical_value_ref`: BLAKE3 over a versioned domain and the length-prefixed
/// compact JSON of the value. These are producer-domain refs, not Molten identities.
pub(super) fn producer_ref<T: serde::Serialize>(domain: &[u8], value: &T) -> Result<String, super::ImportIssue> {
    let canonical = serde_json::to_vec(value).map_err(|_| super::ImportIssue::Decode)?;
    let length = u64::try_from(canonical.len()).map_err(|_| super::ImportIssue::Bounds)?;
    let mut hasher = blake3::Hasher::new();
    hasher.update(domain);
    hasher.update(&length.to_be_bytes());
    hasher.update(&canonical);
    Ok(format!("{}{}", chaoscontrol_smr::DIGEST_PREFIX, hasher.finalize().to_hex()))
}

/// Raw-byte `blake3:` digest, matching `b3sum`.
pub(super) fn raw_digest(bytes: &[u8]) -> String {
    format!("{}{}", chaoscontrol_smr::DIGEST_PREFIX, blake3::hash(bytes).to_hex())
}

/// Admit the supplied campaign trust for this source list and return its producer ref.
// r[impl molten.testing.chaoscontrol_smr_claim_boundary]
pub(super) fn trust(
    trust: &super::ExperimentalTrust,
    campaign_id: &str,
    public_key: &str,
    sources_ref: &str,
) -> Result<String, super::ImportIssue> {
    if trust.schema != super::TRUST_SCHEMA
        || trust.key_class != super::EXPERIMENTAL_KEY_CLASS
        || trust.campaign_id != campaign_id
        || trust.public_key != public_key
        || trust.signature_namespace != super::SIGNATURE_NAMESPACE
        || trust.sources_ref != sources_ref
    {
        return Err(super::ImportIssue::Trust);
    }
    if super::TRUST_NON_CLAIMS.iter().any(|claim| !trust.non_claims.iter().any(|value| value == claim)) {
        return Err(super::ImportIssue::Trust);
    }
    producer_ref(TRUST_DOMAIN, trust)
}

/// Declared-artifact admission (roles, names, digests, bounds) and the execution identity over
/// role, name, digest and size. Locations are not identity.
pub(super) fn execution_ref(artifacts: &[super::RetainedArtifact]) -> Result<String, super::ImportIssue> {
    if artifacts.is_empty() || artifacts.len() > super::MAX_GUEST_ARTIFACTS {
        return Err(super::ImportIssue::Artifact);
    }
    let mut names = std::collections::BTreeSet::new();
    let mut roles = std::collections::BTreeSet::new();
    for artifact in artifacts {
        let role = artifact.role.as_str();
        let is_known = super::REQUIRED_ROLES.contains(&role) || super::OPTIONAL_ROLES.contains(&role);
        if !is_known || artifact.location.is_empty() || !names.insert(artifact.name.as_str()) {
            return Err(super::ImportIssue::Artifact);
        }
        crate::codec::validate_content_ref(&artifact.digest).map_err(|_| super::ImportIssue::Artifact)?;
        roles.insert(role);
    }
    if super::REQUIRED_ROLES.iter().any(|role| !roles.contains(role)) {
        return Err(super::ImportIssue::Artifact);
    }
    let mut identity: Vec<_> = artifacts.iter().map(|a| (&a.role, &a.name, &a.digest, a.bytes)).collect();
    identity.sort();
    producer_ref(EXECUTION_DOMAIN, &identity)
}

/// The one declared artifact of an interpreted role, if any; a repeated role is denied.
pub(super) fn interpreted<'a>(
    artifacts: &'a [super::RetainedArtifact],
    role: &str,
) -> Result<Option<&'a super::RetainedArtifact>, super::ImportIssue> {
    let mut matching = artifacts.iter().filter(|artifact| artifact.role == role);
    let found = matching.next();
    if matching.next().is_some() {
        return Err(super::ImportIssue::Artifact);
    }
    Ok(found)
}

/// Re-measure every interpreted member against its declaration; members and declarations must be
/// the same role set.
pub(super) fn members(
    bundle: &super::GuestExecutionBundle,
    members: &std::collections::BTreeMap<String, String>,
) -> Result<(), super::ImportIssue> {
    for role in super::INTERPRETED_ROLES {
        let declared = interpreted(&bundle.artifacts, role)?;
        match (declared, members.get(role)) {
            (None, None) => {}
            (Some(artifact), Some(text)) => measured(artifact, text.as_bytes())?,
            _ => return Err(super::ImportIssue::Artifact),
        }
    }
    if members.keys().any(|role| !super::INTERPRETED_ROLES.contains(&role.as_str())) {
        return Err(super::ImportIssue::Artifact);
    }
    Ok(())
}

fn measured(artifact: &super::RetainedArtifact, bytes: &[u8]) -> Result<(), super::ImportIssue> {
    let length = u64::try_from(bytes.len()).map_err(|_| super::ImportIssue::Bounds)?;
    if length != artifact.bytes || raw_digest(bytes) != artifact.digest {
        return Err(super::ImportIssue::Artifact);
    }
    Ok(())
}

/// The relative bundle location of each declared interpreted artifact, for the shell to read.
/// This runs before signature verification and only locates bytes; `import` rechecks them all.
pub fn interpreted_locations(bundle_text: &str) -> Result<Vec<(String, String)>, super::ImportIssue> {
    let bundle: super::GuestExecutionBundle =
        super::super::admission::decode_bounded(bundle_text.as_bytes(), super::MAX_GUEST_MEMBER_BYTES)?;
    let mut located = Vec::with_capacity(super::INTERPRETED_ROLES.len());
    for role in super::INTERPRETED_ROLES {
        if let Some(artifact) = interpreted(&bundle.artifacts, role)? {
            let path = std::path::Path::new(&artifact.location);
            let is_relative = path.components().all(|part| matches!(part, std::path::Component::Normal(_)));
            if artifact.location.is_empty() || !is_relative {
                return Err(super::ImportIssue::Artifact);
            }
            located.push((role.to_owned(), artifact.location.clone()));
        }
    }
    Ok(located)
}

/// The declared-source binding recorded in the receipt: the verified closure manifest that every
/// declared guest source names. It does not measure the booted guest image, so the closure image
/// digest is not recorded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub(super) struct DeclaredSources {
    pub binding: &'static str,
    pub manifest_ref: String,
    pub executable_ref: String,
    pub source_ref: String,
    pub source_revision: String,
    pub vcpus_per_guest: u32,
}

/// Consumer artifacts, as a declared-source binding: every guest source in the signed bundle's
/// `sources.json` must name the expected measured Molten closure. ChaosControl copies those refs
/// from the closure manifest; nothing here ties the booted image to the closure.
// r[impl molten.testing.chaoscontrol_smr_profile]
pub(super) fn declared_sources(
    expected: &super::ExpectedGuestExecution,
    inputs: &super::GuestInputs,
    sources: &[chaoscontrol_smr::observation::guest::GuestSource],
) -> Result<DeclaredSources, super::ImportIssue> {
    let manifest = crate::fabric_simulation::bounded_client::verify_guest_closure(
        inputs.closure_manifest.as_bytes(),
        crate::fabric_simulation::bounded_client::GuestClosureSignature {
            public_key_hex: inputs.closure_public_key.trim(),
            signature_hex: inputs.closure_signature.trim(),
        },
    )
    .map_err(|_| super::ImportIssue::Consumer)?;
    if raw_digest(inputs.closure_manifest.as_bytes()) != expected.closure.manifest_ref
        || manifest.binary.blake3 != expected.closure.executable_ref
        || manifest.vcpus_per_guest != crate::fabric_simulation::bounded_client::GUEST_VCPUS
    {
        return Err(super::ImportIssue::Consumer);
    }
    for source in sources {
        if source.executable_ref != manifest.binary.blake3
            || source.source_revision_ref != manifest.source_ref
            || source.adapter_ref != expected.adapter_ref
            || source.launch_contract_ref != expected.launch_contract_ref
        {
            return Err(super::ImportIssue::Consumer);
        }
    }
    Ok(DeclaredSources {
        binding: "declared-sources",
        manifest_ref: expected.closure.manifest_ref.clone(),
        executable_ref: manifest.binary.blake3,
        source_ref: manifest.source_ref,
        source_revision: manifest.source_revision,
        vcpus_per_guest: manifest.vcpus_per_guest,
    })
}
