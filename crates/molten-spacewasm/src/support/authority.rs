pub struct Credential {
    pub token: String,
    pub policy_json: String,
    pub nonce: basalt::ucan::HolderInvocationNonce,
    pub signature: basalt::ucan::SignerSignature,
}

pub trait AuthoritySource: super::continuation::CurrentAdmission {
    fn credential(&self, name: &str, operation: &basalt::ucan::OperationBinding) -> Result<Credential, String>;
    fn services(&self) -> basalt::ucan_enforcement::UcanEnforcementBoundaries<'_>;
    fn trusted_issuer(&self) -> &str;
    fn expected_holder(&self) -> &str;
}

pub trait EffectPort {
    fn perform(&self, name: &str, bytes: &[u8]) -> Result<super::host::Reply, super::continuation::Failure>;
}

pub struct AuthorizedHost {
    pub authority: std::rc::Rc<dyn AuthoritySource>,
    pub effects: std::rc::Rc<dyn EffectPort>,
}

struct ExactProfile(basalt::ucan::OperationProfileId);
impl basalt::ucan::OperationProfileAdmission for ExactProfile {
    fn admit_operation_profile(
        &self,
        profile: &basalt::ucan::OperationProfileId,
    ) -> Result<(), basalt::ucan::OperationProfileAdmissionError> {
        if *profile == self.0 {
            Ok(())
        } else {
            Err(basalt::ucan::OperationProfileAdmissionError::UnknownProfile)
        }
    }
}

fn operation(
    binding: &super::continuation::Binding,
    name: &str,
    bytes: &[u8],
) -> Result<basalt::ucan::OperationBinding, String> {
    let profile = molten_preserves_shell::record("spacewasm-host-operation-profile-v1", vec![
        molten_preserves_shell::string(super::profile::REVISION),
        molten_preserves_shell::string(super::profile::ABI),
    ]);
    let request = molten_preserves_shell::record("spacewasm-host-operation-v1", vec![
        molten_preserves_shell::string(binding.identity()?),
        molten_preserves_shell::string(name),
        molten_preserves_shell::string(molten_preserves_shell::content_ref_from_bytes(bytes)),
    ]);
    let profile = molten_preserves_shell::canonical_bytes(&profile).map_err(|e| e.to_string())?;
    let request = molten_preserves_shell::canonical_bytes(&request).map_err(|e| e.to_string())?;
    Ok(basalt::ucan::OperationBinding::new(
        basalt::ucan::OperationProfileId::from_bytes(*blake3::hash(&profile).as_bytes()),
        basalt::ucan::RequestBindingDigest::from_bytes(*blake3::hash(&request).as_bytes()),
    ))
}

// r[impl molten.spacewasm_core.admission]
impl AuthorizedHost {
    fn authorize(&self, binding: &super::continuation::Binding, name: &str, bytes: &[u8]) -> Result<(), String> {
        if self.authority.current()? != *binding {
            return Err("stale host authority".into());
        }
        let operation = operation(binding, name, bytes)?;
        let credential = self.authority.credential(name, &operation)?;
        let services = self.authority.services();
        let current = super::admission::Current {
            actor: &binding.actor,
            generation: binding.generation,
            authority_ref: &binding.authority,
            resource_ref: &binding.resource,
            expected_issuer: self.authority.trusted_issuer(),
            expected_holder: self.authority.expected_holder(),
        };
        let grants = [super::admission::Credential {
            hostcall: name,
            token: &credential.token,
            policy_json: &credential.policy_json,
        }];
        super::admission::verify_authority(current, &grants, &services)?;
        let resource = format!("molten://spacewasm/{}/{}", binding.actor, binding.generation);
        let profiles = ExactProfile(operation.profile());
        let invocation = basalt::ucan::HolderInvocationRequest::new(
            &credential.token,
            &resource,
            name,
            operation,
            credential.nonce,
            &credential.signature,
        );
        let tokens = basalt::ucan::HolderTokenVerificationContext::new(
            services.verification_time,
            services.key_resolver,
            services.proof_store,
            services.revocations,
            services.verification_limits,
        );
        let policy = basalt::ucan::HolderInvocationPolicyContext::new(
            services.caveat_policies,
            &profiles,
            services.replay,
            services.holder_limits,
        );
        basalt::ucan::verify_holder_signed_invocation(&invocation, &tokens, &policy)
            .map_err(|_| "holder invocation denied")?;
        if self.authority.current()? != *binding {
            return Err("authority changed during verification".into());
        }
        debug_assert!(!binding.actor.is_empty());
        debug_assert!(!name.is_empty());
        Ok(())
    }
}

impl super::host::HostPort for AuthorizedHost {
    fn dispatch(
        &self,
        binding: &super::continuation::Binding,
        name: &str,
        bytes: &[u8],
    ) -> Result<super::host::Reply, super::continuation::Failure> {
        self.authorize(binding, name, bytes).map_err(super::continuation::Failure::Denied)?;
        self.effects.perform(name, bytes)
    }
}
