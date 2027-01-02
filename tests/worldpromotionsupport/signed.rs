use ed25519_dalek::Signer;

/// Far-future grant expiry (2100-01-01T00:00:00Z) in Unix seconds.
pub const GRANT_EXPIRES_AT: u64 = 4_102_444_800;

fn signing_key() -> ed25519_dalek::SigningKey {
    ed25519_dalek::SigningKey::from_bytes(&[11_u8; 32])
}

pub fn nonce(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

/// Signs the canonical record of `authority`'s typed grant with the trusted operator key.
pub fn sign_authority(authority: &mut molten::world_promotion::SignedRolloutAuthority) -> super::TestResult {
    let grant = authority.grant().map_err(|err| super::fail("typed grant", err))?;
    let canonical =
        molten::world_promotion::canonical_rollout_permit(&grant).map_err(|err| super::fail("canonical grant", err))?;
    authority.signer = hex::encode(signing_key().verifying_key().to_bytes());
    authority.signature = hex::encode(signing_key().sign(&canonical.bytes).to_bytes());
    Ok(())
}

fn sign_closure(closure: &mut molten::world_promotion::SignedIntentClosure) -> super::TestResult {
    let canonical = molten::world_promotion::canonical_intent_closure(closure)
        .map_err(|err| super::fail("canonical closure", err))?;
    closure.signer = hex::encode(signing_key().verifying_key().to_bytes());
    closure.signature = hex::encode(signing_key().sign(&canonical.bytes).to_bytes());
    Ok(())
}

fn write_authority(
    path: &std::path::Path,
    authority: &molten::world_promotion::SignedRolloutAuthority,
) -> super::TestResult {
    let value = serde_json::to_value(authority).map_err(|err| super::fail("authority json", err))?;
    super::write(path, value)
}

fn read_authority(path: &std::path::Path) -> super::TestResult<molten::world_promotion::SignedRolloutAuthority> {
    serde_json::from_value(super::read(path)?).map_err(|err| super::fail("authority document", err))
}

/// Signed promotion fixtures whose intent material is published.
pub fn fixtures(
    root: &std::path::Path,
    policy_ref: &super::WorldHeadPolicyRef,
) -> super::TestResult<(String, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
    let fixtures = fixtures_naming_material(root, policy_ref, "adapter")?;
    super::publish_intent(root, "adapter")?;
    Ok(fixtures)
}

/// Signed promotion fixtures whose request declares adapter `adapter` for the
/// release intent while the intent reference (bound by the request and the
/// signed closure) addresses the material for `material_adapter`. Nothing is published.
pub fn fixtures_naming_material(
    root: &std::path::Path,
    policy_ref: &super::WorldHeadPolicyRef,
    material_adapter: &str,
) -> super::TestResult<(String, std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
    let signer_hex = hex::encode(signing_key().verifying_key().to_bytes());
    let authority_ref = super::reference("authority");
    let operation_ref = super::reference("operation");
    let intent_ref = super::reference_for_adapter(material_adapter)?;
    let candidate = super::reference("candidate");
    let mut authority = molten::world_promotion::SignedRolloutAuthority {
        schema: molten::world_promotion::WORLD_PROMOTION_GRANT_SCHEMA.to_string(),
        action: "promote".to_string(),
        branch_id: "release".to_string(),
        authority_ref: authority_ref.clone(),
        policy_ref: policy_ref.as_str().to_string(),
        generation: 1,
        admitted: true,
        candidate_head: Some(candidate.clone()),
        reservation_ref: None,
        attempt_ref: None,
        nonce: nonce("promote"),
        expires_at: GRANT_EXPIRES_AT,
        signer: String::new(),
        signature: String::new(),
    };
    sign_authority(&mut authority)?;
    let mut closure = molten::world_promotion::SignedIntentClosure {
        schema: molten::world_promotion::WORLD_PROMOTION_INTENT_CLOSURE_SCHEMA.to_string(),
        operation_ref: operation_ref.clone(),
        branch_id: "release".to_string(),
        candidate_head: candidate.clone(),
        expected_generation: 1,
        intent_refs: vec![intent_ref.clone()],
        complete: true,
        signer: String::new(),
        signature: String::new(),
    };
    sign_closure(&mut closure)?;
    let request = serde_json::json!({
        "operation_ref": operation_ref,
        "branch_id": "release",
        "expected_head": super::reference("active"),
        "candidate_head": candidate,
        "expected_generation": 1,
        "policy_ref": policy_ref.as_str(),
        "authority_ref": authority_ref,
        "authority_admitted": false,
        "intent_closure_complete": false,
        "simulation_only": false,
        "intents": [{
            "intent_ref": intent_ref,
            "semantic_ref": super::reference("semantic"),
            "handler_ref": super::reference("handler"),
            "adapter_ref": super::reference("adapter"),
            "release_class": "release",
        }],
    });
    let request_path = root.join("request.json");
    let authority_path = root.join("authority.json");
    let closure_path = root.join("closure.json");
    super::write(&request_path, request)?;
    write_authority(&authority_path, &authority)?;
    let closure_value = serde_json::to_value(&closure).map_err(|err| super::fail("closure json", err))?;
    super::write(&closure_path, closure_value)?;
    debug_assert!(request_path.is_file() && authority_path.is_file());
    debug_assert!(closure_path.is_file() && !signer_hex.is_empty());
    Ok((signer_hex, request_path, authority_path, closure_path))
}

/// Re-signs the grant at `path` with `admitted`.
pub fn resign_authority(path: &std::path::Path, admitted: bool) -> super::TestResult {
    let mut authority = read_authority(path)?;
    authority.admitted = admitted;
    sign_authority(&mut authority)?;
    write_authority(path, &authority)
}

/// Edits the grant at `path` with `edit`, re-signs it, and writes it back.
pub fn edit_authority(
    path: &std::path::Path,
    edit: impl FnOnce(&mut molten::world_promotion::SignedRolloutAuthority),
) -> super::TestResult {
    let mut authority = read_authority(path)?;
    edit(&mut authority);
    sign_authority(&mut authority)?;
    write_authority(path, &authority)
}

/// One operator grant derived from the promotion grant: its action, exact target, generation,
/// admission and single-use nonce.
pub struct OperatorGrant<'a> {
    pub action: &'a str,
    pub reservation_ref: &'a str,
    pub attempt_ref: Option<&'a str>,
    pub generation: u64,
    pub admitted: bool,
    pub nonce_label: &'a str,
}

/// Writes to `target` the grant at `source` re-issued and re-signed by the trusted operator key
/// as `grant`.
pub fn write_operator_authority(
    source: &std::path::Path,
    target: &std::path::Path,
    grant: &OperatorGrant<'_>,
) -> super::TestResult {
    let mut authority = read_authority(source)?;
    authority.action = grant.action.to_string();
    authority.candidate_head = None;
    authority.reservation_ref = Some(grant.reservation_ref.to_string());
    authority.attempt_ref = grant.attempt_ref.map(ToString::to_string);
    authority.generation = grant.generation;
    authority.admitted = grant.admitted;
    authority.nonce = nonce(grant.nonce_label);
    sign_authority(&mut authority)?;
    write_authority(target, &authority)
}

pub fn resign_closure(path: &std::path::Path, complete: bool) -> super::TestResult {
    let mut closure: molten::world_promotion::SignedIntentClosure =
        serde_json::from_value(super::read(path)?).map_err(|err| super::fail("closure document", err))?;
    closure.complete = complete;
    sign_closure(&mut closure)?;
    let value = serde_json::to_value(&closure).map_err(|err| super::fail("closure json", err))?;
    super::write(path, value)
}
