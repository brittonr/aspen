//! Signed local authority and intent-closure facts for one promotion transaction.
//!
//! The files are explicit operator inputs. They are verified before use and do
//! not turn a caller-provided boolean into authority. Signatures cover canonical
//! packed Preserves records, never delimiter-joined text.
// pqc-interop-quarantine: world-promotion v1 Ed25519 operator-fact verification interop pending
// ML-DSA-87 promotion v2 migration

mod grant;

use ed25519_dalek::Verifier;
use molten_core::world_promotion::*;
use serde::Deserialize;
use serde::Serialize;

use super::WorldPromotionCurrentPort;

/// The JSON carrier of one signed grant. The signature covers the canonical record of the typed
/// grant it parses to (`canonical_rollout_permit`); exactly the target fields of `action` must
/// be present.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SignedRolloutAuthority {
    pub schema: String,
    pub action: String,
    pub branch_id: String,
    pub authority_ref: String,
    pub policy_ref: String,
    pub generation: u64,
    pub admitted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_head: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reservation_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attempt_ref: Option<String>,
    pub nonce: String,
    pub expires_at: u64,
    pub signer: String,
    pub signature: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SignedIntentClosure {
    pub schema: String,
    pub operation_ref: String,
    pub branch_id: String,
    pub candidate_head: String,
    pub expected_generation: u64,
    pub intent_refs: Vec<String>,
    pub complete: bool,
    pub signer: String,
    pub signature: String,
}

pub struct ObservedRolloutState {
    pub grant: RolloutPermit,
    pub observed_unix_seconds: u64,
    pub closure: SignedIntentClosure,
    material: super::LocalIntentArchive,
}

impl ObservedRolloutState {
    /// Reads the content-addressed material for every plan intent now, at
    /// application time, and requires it to match the plan exactly.
    fn is_intent_material_available(
        &self,
        plan: &molten_core::world_promotion::RolloutBlueprint,
    ) -> molten_node_host::error::Result<bool> {
        let mut material = Vec::with_capacity(plan.intents.len());
        for intent in &plan.intents {
            match self.material.read(&intent.intent_ref)? {
                Some(stored) => material.push(stored),
                None => return Ok(false),
            }
        }
        Ok(intent_material_matches(plan, &material))
    }
}

impl WorldPromotionCurrentPort for ObservedRolloutState {
    // r[impl molten.world_promotion.transaction]
    fn observe_transaction(
        &mut self,
        plan: &molten_core::world_promotion::RolloutBlueprint,
    ) -> molten_node_host::error::Result<molten_core::world_promotion::RolloutTransactionFacts> {
        let expected_intents = plan
            .intents
            .iter()
            .map(|intent| intent.intent_ref.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let closure_intents =
            self.closure.intent_refs.iter().map(String::as_str).collect::<std::collections::BTreeSet<_>>();
        let is_closure_intents_unique = closure_intents.len() == self.closure.intent_refs.len();
        let is_closure_complete = self.closure.complete
            && is_closure_intents_unique
            && self.closure.operation_ref == plan.operation_ref.as_str()
            && self.closure.branch_id == plan.before.branch_id.as_str()
            && self.closure.candidate_head == plan.after.head.as_str()
            && self.closure.expected_generation == plan.before.generation
            && expected_intents == closure_intents;
        debug_assert!(expected_intents.len() <= plan.intents.len());
        debug_assert!(closure_intents.len() <= self.closure.intent_refs.len());
        Ok(molten_core::world_promotion::RolloutTransactionFacts {
            grant: self.grant.clone(),
            observed_unix_seconds: self.observed_unix_seconds,
            intent_closure_complete: is_closure_complete,
            intent_material_available: self.is_intent_material_available(plan)?,
            reservation_refs: plan.reservations.iter().map(|reservation| reservation.reservation_ref.clone()).collect(),
        })
    }
}

/// The signed inputs of one promotion and the wall-clock time they are decided at.
pub struct ObservedStateInput<'a> {
    pub state_root: &'a std::path::Path,
    pub authority_path: &'a std::path::Path,
    pub closure_path: &'a std::path::Path,
    pub trusted_signer: &'a str,
    pub branch_id: &'a str,
    pub observed_unix_seconds: u64,
}

/// Verifies the signed promotion grant and intent closure for `branch_id`. The live branch head
/// and grant consumption are read later, inside the store's write transaction.
pub fn read_observed_state(input: ObservedStateInput<'_>) -> molten_node_host::error::Result<ObservedRolloutState> {
    let grant = read_rollout_grant(input.authority_path, input.trusted_signer)?;
    let closure = read_closure(input.closure_path, input.trusted_signer)?;
    if grant.branch_id.as_str() != input.branch_id || closure.branch_id != input.branch_id {
        return Err(molten_node_host::error::Failure::invalid_harness("signed promotion input names the wrong branch"));
    }
    let root = molten_node_host::node_state::DirectoryRoot::open(input.state_root)?;
    let storage = root.namespace(molten_node_host::node_state::NamespaceKind::Storage)?;
    Ok(ObservedRolloutState {
        grant,
        observed_unix_seconds: input.observed_unix_seconds,
        closure,
        material: super::LocalIntentArchive::from_storage(storage),
    })
}

/// Reads and verifies one signed promotion or operator grant. Verification establishes who signed
/// which exact action, target, nonce and expiry; it does not establish that the grant is current:
/// the store decides that against the live head and consumed nonces inside its write transaction.
// r[impl molten.world_commit.promotion_authority_action_and_canonical_binding]
pub fn read_rollout_grant(
    path: &std::path::Path,
    trusted_signer: &str,
) -> molten_node_host::error::Result<RolloutPermit> {
    let authority: SignedRolloutAuthority = read_json(path)?;
    verify_rollout_grant(&authority, trusted_signer)
}

/// Verifies one parsed grant document against the trusted operator key.
pub fn verify_rollout_grant(
    authority: &SignedRolloutAuthority,
    trusted_signer: &str,
) -> molten_node_host::error::Result<RolloutPermit> {
    if authority.schema != super::WORLD_PROMOTION_GRANT_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness("promotion authority schema is unsupported"));
    }
    let grant = authority.grant()?;
    let canonical = super::canonical_rollout_permit(&grant)?;
    verify(
        SignatureCheck {
            trusted_signer,
            signer: &authority.signer,
            signature: &authority.signature,
        },
        &canonical.bytes,
    )?;
    Ok(grant)
}

pub(super) fn read_closure(
    path: &std::path::Path,
    trusted_signer: &str,
) -> molten_node_host::error::Result<SignedIntentClosure> {
    let closure: SignedIntentClosure = read_json(path)?;
    verify_closure(&closure, trusted_signer)?;
    Ok(closure)
}

pub(super) fn verify_closure(
    closure: &SignedIntentClosure,
    trusted_signer: &str,
) -> molten_node_host::error::Result<()> {
    if closure.schema != super::WORLD_PROMOTION_INTENT_CLOSURE_SCHEMA {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "promotion intent-closure schema is unsupported",
        ));
    }
    let has_empty_ref = closure.operation_ref.trim().is_empty()
        || closure.branch_id.trim().is_empty()
        || closure.candidate_head.trim().is_empty();
    if has_empty_ref || closure.expected_generation == 0 {
        return Err(molten_node_host::error::Failure::invalid_harness("promotion intent closure is incomplete"));
    }
    if closure.intent_refs.len() > molten_core::world_promotion::MAX_WORLD_PROMOTION_INTENTS {
        return Err(molten_node_host::error::Failure::invalid_harness("promotion intent closure exceeds its bound"));
    }
    let canonical = super::canonical_intent_closure(closure)?;
    debug_assert_eq!(closure.schema, super::WORLD_PROMOTION_INTENT_CLOSURE_SCHEMA);
    debug_assert!(closure.expected_generation > 0);
    verify(
        SignatureCheck {
            trusted_signer,
            signer: &closure.signer,
            signature: &closure.signature,
        },
        &canonical.bytes,
    )
}

struct SignatureCheck<'a> {
    trusted_signer: &'a str,
    signer: &'a str,
    signature: &'a str,
}

fn verify(check: SignatureCheck<'_>, message: &[u8]) -> molten_node_host::error::Result<()> {
    if check.signer != check.trusted_signer {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "promotion signer does not match the trusted operator key",
        ));
    }
    let key_bytes = decode_hex(check.signer, 32)?;
    let mut key_array = [0_u8; 32];
    key_array.copy_from_slice(&key_bytes);
    let key = ed25519_dalek::VerifyingKey::from_bytes(&key_array).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("promotion signer key is invalid: {error}"))
    })?;
    let signature_bytes = decode_hex(check.signature, 64)?;
    let signature = ed25519_dalek::Signature::from_slice(&signature_bytes).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("promotion signature is invalid: {error}"))
    })?;
    debug_assert_eq!(check.signer, check.trusted_signer);
    debug_assert_eq!(signature_bytes.len(), 64);
    key.verify(message, &signature).map_err(|error| {
        molten_node_host::error::Failure::invalid_harness(format!("promotion signature does not verify: {error}"))
    })
}

fn decode_hex(value: &str, expected_bytes: usize) -> molten_node_host::error::Result<Vec<u8>> {
    if value.len() != expected_bytes.saturating_mul(2) {
        return Err(molten_node_host::error::Failure::invalid_harness("promotion hex input has the wrong length"));
    }
    let mut bytes = Vec::with_capacity(expected_bytes);
    let mut chars = value.bytes();
    while let (Some(high), Some(low)) = (chars.next(), chars.next()) {
        bytes.push((hex_nibble(high)? << 4) | hex_nibble(low)?);
    }
    Ok(bytes)
}

fn hex_nibble(value: u8) -> molten_node_host::error::Result<u8> {
    match value {
        b'0'..=b'9' => Ok(value.saturating_sub(b'0')),
        b'a'..=b'f' => Ok((value.saturating_sub(b'a')).saturating_add(10)),
        b'A'..=b'F' => Ok((value.saturating_sub(b'A')).saturating_add(10)),
        _ => Err(molten_node_host::error::Failure::invalid_harness("promotion hex input contains a non-hex digit")),
    }
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &std::path::Path) -> molten_node_host::error::Result<T> {
    let bytes = std::fs::read(path)?;
    serde_json::from_slice(&bytes)
        .map_err(|error| molten_node_host::error::Failure::invalid_harness(format!("{}: {error}", path.display())))
}
