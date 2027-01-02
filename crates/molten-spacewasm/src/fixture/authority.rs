//! Isolated fixture signing roots, never selected by normal actor execution.

pub(crate) const POLICY: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../config/spacewasm/fixturepolicy.json"));
static PROOFS: basalt::ucan::ProofCollection = basalt::ucan::ProofCollection::empty();
struct Caveats;
impl basalt::ucan::CaveatPolicySet for Caveats {
    fn policy_for(&self, _: &basalt::ucan::CaveatIdentifier) -> Option<&dyn basalt::ucan::CaveatPolicy> {
        None
    }
}

struct Replay(std::cell::RefCell<std::collections::BTreeSet<(String, [u8; 32])>>);
impl basalt::ucan::HolderInvocationReplayAdmission for Replay {
    fn admit_holder_invocation(
        &self,
        candidate: &basalt::ucan::HolderInvocationReplayCandidate<'_>,
    ) -> Result<(), basalt::ucan::HolderInvocationReplayError> {
        let key = (candidate.audience().as_str().to_owned(), *candidate.nonce().as_bytes());
        let mut seen = self.0.borrow_mut();
        if seen.len() >= 64 {
            return Err(basalt::ucan::HolderInvocationReplayError::Backend);
        }
        if seen.insert(key) {
            Ok(())
        } else {
            Err(basalt::ucan::HolderInvocationReplayError::Duplicate)
        }
    }
}

const FIXTURE_MAX_PROOF_DEPTH: usize = 16;
const FIXTURE_MAX_PROOF_COUNT: usize = 64;
const FIXTURE_MAX_COMPACT_TOKEN_BYTES: usize = 64 * 1024;
const FIXTURE_MAX_AUDIENCE_BYTES: usize = 512;
const FIXTURE_MAX_RESOURCE_BYTES: usize = 4 * 1024;
const FIXTURE_MAX_ABILITY_BYTES: usize = 256;

pub(crate) struct Authority {
    current: std::cell::RefCell<super::continuation::Binding>,
    holder: basalt::ucan::Ed25519InMemorySigner,
    audience: basalt::ucan::AudienceDid,
    issuer: String,
    token: String,
    keys: basalt::ucan::KeyResolutionContext,
    nonce: std::cell::Cell<u8>,
    replay: Replay,
    verification_limits: basalt::ucan::VerificationLimits,
    holder_limits: basalt::ucan::HolderInvocationLimits,
}

impl Authority {
    pub fn new(mut binding: super::continuation::Binding) -> Result<Self, String> {
        if binding.actor != "fixture" || binding.generation != 1 {
            return Err("isolated fixture scope required".into());
        }
        let issuer = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes([117; 32]);
        let holder = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes([119; 32]);
        let audience =
            basalt::ucan::AudienceDid::from(basalt::ucan::TokenSigner::issuer(&holder).map_err(|e| e.to_string())?);
        let issuer_id = basalt::ucan::TokenSigner::issuer(&issuer).map_err(|e| e.to_string())?.as_str().to_owned();
        let keys = basalt::ucan::KeyResolutionContext::new(vec![
            issuer.verification_key().map_err(|e| e.to_string())?,
            holder.verification_key().map_err(|e| e.to_string())?,
        ]);
        let resource = format!("molten://spacewasm/{}/{}", binding.actor, binding.generation);
        let grants = ["assert", "send"]
            .iter()
            .map(|ability| {
                basalt::ucan::CapabilityDocument::new(resource.clone(), (*ability).to_owned())
                    .map_err(|e| e.to_string())
            })
            .collect::<Result<Vec<_>, _>>()?;
        let capabilities = basalt::ucan::CapabilitySet::new(grants).map_err(|e| e.to_string())?;
        let token = basalt::ucan::issue_token_with_signer(
            &issuer,
            &audience,
            &capabilities,
            &basalt::ucan::ProofReferences::empty(),
            basalt::ucan::TokenTimeBounds::new(100, 200).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        binding.authority = super::admission::authority_ref(super::admission::grants::AuthorityRefSpec {
            issuer: &issuer_id,
            holder: audience.as_str(),
            policy_json: POLICY,
            resource: &resource,
        })?;
        let verification_limits = basalt::ucan::VerificationLimits::new(
            FIXTURE_MAX_PROOF_DEPTH,
            FIXTURE_MAX_PROOF_COUNT,
            FIXTURE_MAX_COMPACT_TOKEN_BYTES,
        );
        let holder_limits = basalt::ucan::HolderInvocationLimits::try_new(
            FIXTURE_MAX_AUDIENCE_BYTES,
            FIXTURE_MAX_RESOURCE_BYTES,
            FIXTURE_MAX_ABILITY_BYTES,
        )
        .map_err(|e| e.to_string())?;
        debug_assert_eq!(binding.actor, "fixture");
        debug_assert!(!binding.authority.is_empty());
        Ok(Self {
            current: std::cell::RefCell::new(binding),
            holder,
            audience,
            issuer: issuer_id,
            token: token.as_str().to_owned(),
            keys,
            nonce: std::cell::Cell::new(0),
            replay: Replay(std::cell::RefCell::new(std::collections::BTreeSet::new())),
            verification_limits,
            holder_limits,
        })
    }

    pub fn advance_generation(&self) {
        let mut state = self.current.borrow_mut();
        state.generation = state.generation.saturating_add(1);
    }

    pub fn with_admission<T>(&self, operation: impl FnOnce(super::admission::Authority<'_>) -> T) -> Result<T, String> {
        let current = self.current.borrow();
        let context = super::admission::Current {
            actor: &current.actor,
            generation: current.generation,
            authority_ref: &current.authority,
            resource_ref: &current.resource,
            expected_issuer: &self.issuer,
            expected_holder: self.audience.as_str(),
        };
        let credentials = [
            super::admission::Credential {
                hostcall: "assert",
                token: &self.token,
                policy_json: POLICY,
            },
            super::admission::Credential {
                hostcall: "send",
                token: &self.token,
                policy_json: POLICY,
            },
        ];
        let grant = super::admission::verify_authority(
            context,
            &credentials,
            &super::authority::AuthoritySource::services(self),
        )?;
        debug_assert_eq!(credentials.len(), 2);
        debug_assert!(!self.token.is_empty());
        Ok(operation(grant))
    }
}

impl super::continuation::CurrentAdmission for Authority {
    fn current(&self) -> Result<super::continuation::Binding, String> {
        Ok(self.current.borrow().clone())
    }
}

impl super::authority::AuthoritySource for Authority {
    fn credential(
        &self,
        name: &str,
        operation: &basalt::ucan::OperationBinding,
    ) -> Result<super::authority::Credential, String> {
        let sequence = self.nonce.get().checked_add(1).ok_or("fixture nonce bound")?;
        self.nonce.set(sequence);
        let nonce = basalt::ucan::HolderInvocationNonce::from_bytes([sequence; 32]);
        let current = self.current.borrow();
        let resource = format!("molten://spacewasm/{}/{}", current.actor, current.generation);
        let request = basalt::ucan::HolderInvocationSigningRequest::new(
            &self.token,
            &self.audience,
            &resource,
            name,
            *operation,
            nonce,
        );
        let signature =
            basalt::ucan::sign_holder_invocation(&request, &self.holder, self.verification_limits, self.holder_limits)
                .map_err(|e| e.to_string())?;
        debug_assert!(sequence > 0);
        debug_assert!(!resource.is_empty());
        Ok(super::authority::Credential {
            token: self.token.clone(),
            policy_json: POLICY.into(),
            nonce,
            signature,
        })
    }
    fn services(&self) -> basalt::ucan_enforcement::UcanEnforcementBoundaries<'_> {
        basalt::ucan_enforcement::UcanEnforcementBoundaries {
            verification_time: basalt::ucan::VerificationTime::from_unix_seconds(150),
            key_resolver: &self.keys,
            trusted_roots: core::slice::from_ref(&self.issuer),
            proof_store: &PROOFS,
            revocations: &basalt::ucan::NoRevocations,
            caveat_policies: &Caveats,
            replay: &self.replay,
            verification_limits: self.verification_limits,
            holder_limits: self.holder_limits,
        }
    }
    fn trusted_issuer(&self) -> &str {
        &self.issuer
    }
    fn expected_holder(&self) -> &str {
        self.audience.as_str()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Authority {
        let reference = |bytes: &[u8]| molten_preserves_shell::content_ref_from_bytes(bytes);
        Authority::new(super::super::continuation::Binding {
            actor: "fixture".into(),
            generation: 1,
            artifact: reference(b"module"),
            profile: reference(b"profile"),
            input: reference(b"input"),
            authority: String::new(),
            resource: reference(b"resource"),
            effects: reference(b"effect-plan"),
        })
        .expect("fixture authority")
    }

    struct VerifyCase<'a> {
        actor: &'a str,
        policy_json: &'a str,
    }

    fn verify(source: &Authority, case: VerifyCase<'_>) -> Result<(), String> {
        let current = source.current.borrow();
        let context = super::super::admission::Current {
            actor: case.actor,
            generation: current.generation,
            authority_ref: &current.authority,
            resource_ref: &current.resource,
            expected_issuer: &source.issuer,
            expected_holder: source.audience.as_str(),
        };
        let credentials = [super::super::admission::Credential {
            hostcall: "assert",
            token: &source.token,
            policy_json: case.policy_json,
        }];
        assert!(!source.token.is_empty());
        assert!(!current.authority.is_empty());
        super::super::admission::verify_authority(
            context,
            &credentials,
            &super::super::authority::AuthoritySource::services(source),
        )
        .map(|_| ())
    }

    // r[verify molten.runtime_spine.admission_and_capability_hardening]
    #[test]
    fn credential_policy_must_be_the_policy_bound_into_current_authority() {
        let source = fixture();
        verify(&source, VerifyCase {
            actor: "fixture",
            policy_json: POLICY,
        })
        .expect("bound policy admits");
        let permissive = r#"{"version":1,"rules":[]}"#;
        let error = verify(&source, VerifyCase {
            actor: "fixture",
            policy_json: permissive,
        })
        .expect_err("substituted policy must deny");
        assert!(error.contains("policy is not the policy bound"), "{error}");
    }

    // r[verify molten.runtime_spine.admission_and_capability_hardening]
    #[test]
    fn actor_resource_segment_rejects_path_injection() {
        let source = fixture();
        for actor in ["fixture/1", "fixture/../other", "..", "", "a\\b", "fix ture"] {
            let error = verify(&source, VerifyCase {
                actor,
                policy_json: POLICY,
            })
            .expect_err("non-nominal actor must deny");
            assert!(error.contains("nominal resource segment"), "{actor}: {error}");
        }
    }
}
