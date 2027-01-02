/// Authenticates an exact unsigned request and the Raft term it is fenced to. The service must
/// durably consume the nonce before effects, and a write executes only on the leader of
/// `fence_term`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedInvocation {
    pub client_scope_ref: String,
    pub request_digest: String,
    pub nonce: [u8; 32],
    /// Raft term whose leader may execute a signed write. Reads are not fenced.
    pub fence_term: u64,
    pub signature: Vec<u8>,
}

/// Signature purpose for client invocations; v2 binds `fence_term` inside the signed payload.
const INVOCATION_PURPOSE: &str = "live-client-invocation-v2";

pub fn sign_request<T: serde::Serialize>(
    key: &iroh::SecretKey,
    grant: &super::VerifiedGrant,
    unsigned_request: &T,
    nonce: [u8; 32],
    fence_term: u64,
) -> crate::failures::Result<SignedInvocation> {
    if key.public().to_string() != grant.grant().client_public_key {
        return Err(super::denied("client request key or nonce not admitted"));
    }
    sign_invocation(key, &grant.grant().client_scope_ref, unsigned_request, nonce, fence_term)
}

/// Signs `unsigned_request` for `client_scope_ref` with `key`; [`sign_request`] first admits the
/// key against the grant that names the scope.
pub(crate) fn sign_invocation<T: serde::Serialize>(
    key: &iroh::SecretKey,
    client_scope_ref: &str,
    unsigned_request: &T,
    nonce: [u8; 32],
    fence_term: u64,
) -> crate::failures::Result<SignedInvocation> {
    if nonce == [0; 32] {
        return Err(super::denied("client request key or nonce not admitted"));
    }
    let request_digest = super::canonical::identity("unsigned-live-client-request", unsigned_request)?;
    let signature =
        super::canonical::sign(INVOCATION_PURPOSE, &(client_scope_ref, &request_digest, nonce, fence_term), key)?;
    Ok(SignedInvocation {
        client_scope_ref: client_scope_ref.to_owned(),
        request_digest,
        nonce,
        fence_term,
        signature,
    })
}

pub fn verify_request<T: serde::Serialize>(
    grant: &super::VerifiedGrant,
    unsigned_request: &T,
    authorization: &SignedInvocation,
) -> crate::failures::Result<()> {
    if authorization.client_scope_ref != grant.grant().client_scope_ref {
        return Err(super::denied("client invocation grant, nonce, or exact request mismatch"));
    }
    verify_invocation(&grant.grant().client_public_key, unsigned_request, authorization)
}

/// Verifies that `client_public_key` signed `authorization` over exactly `unsigned_request`, its
/// nonce and its fence term. Proves who signed, not that a grant admits the scope it names: that
/// is [`verify_request`].
pub fn verify_invocation<T: serde::Serialize>(
    client_public_key: &str,
    unsigned_request: &T,
    authorization: &SignedInvocation,
) -> crate::failures::Result<()> {
    if authorization.nonce == [0; 32]
        || authorization.request_digest != super::canonical::identity("unsigned-live-client-request", unsigned_request)?
    {
        return Err(super::denied("client invocation grant, nonce, or exact request mismatch"));
    }
    debug_assert_ne!(authorization.nonce, [0; 32]);
    debug_assert!(!authorization.request_digest.is_empty());
    super::canonical::verify(
        super::canonical::VerificationTarget {
            purpose: INVOCATION_PURPOSE,
            public_key: client_public_key,
        },
        &(
            &authorization.client_scope_ref,
            &authorization.request_digest,
            authorization.nonce,
            authorization.fence_term,
        ),
        &authorization.signature,
    )
}

/// Durably record an authenticated invocation's `(client scope, nonce)` replay marker in `root`
/// before any effect. The marker is a node-state file, independent of Raft log compaction; a second
/// consumption on the same node is denied.
// r[impl molten.consensus.reliability_replay_and_failstop]
pub fn consume_nonce(
    root: &crate::node_state::DirectoryRoot,
    authorization: &SignedInvocation,
) -> crate::failures::Result<()> {
    let identity = crate::codec::record("live-client-replay-v1", vec![
        crate::codec::string(&authorization.client_scope_ref),
        preserves::IOValue::bytes(authorization.nonce),
    ]);
    let reference = crate::codec::canonical_hash(&identity)?;
    let digest = reference
        .strip_prefix("blake3:")
        .ok_or_else(|| super::denied("client replay marker reference is not a BLAKE3 reference"))?;
    let path = crate::node_state::RelativePath::parse(&format!("coordination-client-{digest}.preserves"))?;
    root.write_new(&path, &crate::codec::canonical_bytes(&identity)?)
}

/// The executing leader admits a signed write only in the Raft term the client fenced it to.
///
/// Every write of term `t` is admitted by the unique leader of `t`, which consumes the nonce with
/// [`consume_nonce`] before proposing. A replay in the same term meets that durable marker; a
/// replay after failover meets a later term. Both are denied before any effect, whatever the Raft
/// request window has compacted. A legitimate retry is re-signed for the current term with a fresh
/// nonce.
// r[impl molten.consensus.reliability_replay_and_failstop]
pub fn require_write_fence(authorization: &SignedInvocation, current_term: u64) -> crate::failures::Result<()> {
    if authorization.fence_term != current_term {
        return Err(super::denied(format!(
            "signed write is fenced to Raft term {} but the leader term is {current_term}",
            authorization.fence_term
        )));
    }
    Ok(())
}
