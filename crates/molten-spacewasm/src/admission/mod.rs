pub(crate) mod grants;
#[cfg(test)]
mod tests;

pub use self::grants::Credential;
pub use self::grants::Current;
pub use self::grants::verify_authority;

pub(crate) fn authority_ref(spec: grants::AuthorityRefSpec<'_>) -> Result<String, String> {
    grants::authority_ref(spec)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum Blocker {
    ProfileAbsent,
    EngineMismatch,
    Profile(String),
    ArtifactMismatch,
    Module(String),
    StaleAuthority,
    StaleResources,
    HostcallDenied(String),
    MissingEvidence,
    EvidenceArtifactMismatch,
}

/// Current scheduler facts, not evidence submitted by the guest.
pub struct Authority<'a> {
    pub(super) actor: &'a str,
    pub(super) generation: u64,
    pub(super) authority_ref: &'a str,
    pub(super) resource_ref: &'a str,
    pub(super) allowed_hostcalls: Vec<String>,
}

pub struct Request<'a> {
    pub engine: &'a str,
    pub profile: Option<&'a super::profile::Profile>,
    pub bytes: &'a [u8],
    pub artifact_ref: &'a str,
    pub actor: &'a str,
    pub generation: u64,
    pub authority_ref: &'a str,
    pub resource_ref: &'a str,
    pub current: Authority<'a>,
    pub evidence: Option<&'a super::evidence::Verified>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub(super) profile: super::profile::Profile,
    pub(super) profile_ref: String,
    pub(super) artifact_ref: String,
    pub(super) actor: String,
    pub(super) generation: u64,
    pub(super) authority_ref: String,
    pub(super) resource_ref: String,
    pub(super) evidence_ref: String,
    pub(super) fixture_name: String,
    pub(super) input_ref: String,
    pub(super) hostcalls: Vec<String>,
    pub(super) memory_pages: u32,
    pub(super) table_elements: u32,
}

impl Plan {
    pub fn profile(&self) -> &super::profile::Profile {
        &self.profile
    }
    pub fn profile_ref(&self) -> &str {
        &self.profile_ref
    }
    pub fn artifact_ref(&self) -> &str {
        &self.artifact_ref
    }
    pub fn actor(&self) -> &str {
        &self.actor
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn authority_ref(&self) -> &str {
        &self.authority_ref
    }
    pub fn resource_ref(&self) -> &str {
        &self.resource_ref
    }
    pub fn evidence_ref(&self) -> &str {
        &self.evidence_ref
    }
    pub fn fixture_name(&self) -> &str {
        &self.fixture_name
    }
    pub fn input_ref(&self) -> &str {
        &self.input_ref
    }
    pub fn hostcalls(&self) -> &[String] {
        &self.hostcalls
    }
    pub fn memory_pages(&self) -> u32 {
        self.memory_pages
    }
    pub fn table_elements(&self) -> u32 {
        self.table_elements
    }
}

// r[impl molten.spacewasm_core.admission]
// r[impl molten.spacewasm_core.functional_core]
pub fn admit(request: Request<'_>) -> Result<Plan, Vec<Blocker>> {
    let mut blockers = Vec::new();
    if request.engine != super::profile::ID {
        blockers.push(Blocker::EngineMismatch);
    }
    let Some(profile) = request.profile else {
        blockers.push(Blocker::ProfileAbsent);
        return Err(blockers);
    };
    if let Err(error) = profile.validate() {
        blockers.push(Blocker::Profile(error));
    }
    let inspection = super::inspection::inspect(request.bytes, profile);
    let observed = match inspection {
        Ok(observed) => Some(observed),
        Err(error) => {
            blockers.push(Blocker::Module(error));
            None
        }
    };
    if observed.as_ref().is_some_and(|facts| facts.artifact_ref != request.artifact_ref) {
        blockers.push(Blocker::ArtifactMismatch);
    }
    blockers.extend(check_current(&request));
    if let Some(facts) = &observed {
        for name in &facts.hostcalls {
            if !request.current.allowed_hostcalls.contains(name) {
                blockers.push(Blocker::HostcallDenied(name.clone()));
            }
        }
    }
    match request.evidence {
        None => blockers.push(Blocker::MissingEvidence),
        Some(evidence) if evidence.artifact_ref() != request.artifact_ref => {
            blockers.push(Blocker::EvidenceArtifactMismatch);
        }
        Some(_) => {}
    }
    blockers.sort();
    blockers.dedup();
    if !blockers.is_empty() {
        return Err(blockers);
    }
    let facts = observed.ok_or_else(|| vec![Blocker::Module("inspection unavailable".into())])?;
    let evidence = request.evidence.ok_or_else(|| vec![Blocker::MissingEvidence])?;
    debug_assert_eq!(facts.artifact_ref, request.artifact_ref);
    debug_assert_eq!(evidence.artifact_ref(), request.artifact_ref);
    Ok(Plan {
        profile: profile.clone(),
        profile_ref: profile.content_ref().map_err(|error| vec![Blocker::Profile(error)])?,
        artifact_ref: facts.artifact_ref,
        actor: request.actor.into(),
        generation: request.generation,
        authority_ref: request.authority_ref.into(),
        resource_ref: request.resource_ref.into(),
        evidence_ref: evidence.evidence_ref().into(),
        hostcalls: facts.hostcalls,
        fixture_name: evidence.fixture_name().into(),
        input_ref: evidence.input_ref().into(),
        memory_pages: facts.memory_pages,
        table_elements: facts.table_elements,
    })
}

fn check_current(request: &Request<'_>) -> Vec<Blocker> {
    let mut blockers = Vec::new();
    let is_actor_matching = is_nominal_actor(request.actor)
        && request.actor == request.current.actor
        && request.generation == request.current.generation;
    let is_authority_matching = is_ref(request.authority_ref) && request.authority_ref == request.current.authority_ref;
    if !is_actor_matching || !is_authority_matching {
        blockers.push(Blocker::StaleAuthority);
    }
    if !is_ref(request.resource_ref) || request.resource_ref != request.current.resource_ref {
        blockers.push(Blocker::StaleResources);
    }
    blockers
}

pub(super) fn is_ref(value: &str) -> bool {
    value.strip_prefix("blake3:").is_some_and(|digest| {
        digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    })
}

const MAX_ACTOR_BYTES: usize = 128;

/// An actor names exactly one resource path segment: no separators, dot segments or other
/// characters that could splice another actor's `molten://spacewasm/<actor>/<generation>` resource.
// r[impl molten.runtime_spine.admission_and_capability_hardening]
pub(super) fn is_nominal_actor(actor: &str) -> bool {
    !actor.is_empty()
        && actor.len() <= MAX_ACTOR_BYTES
        && actor != "."
        && actor != ".."
        && actor.bytes().all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b':'))
}
