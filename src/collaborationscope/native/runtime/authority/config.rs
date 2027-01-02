/// Parsed operator authority declaration, not yet bound to node roots.
pub(crate) struct Unbound;

pub(crate) struct Bound {
    root: crate::node_state::DirectoryRoot,
    profile: crate::fabric_time::AdmittedTimeProfile,
    replay: std::rc::Rc<crate::collaboration_scope::NonceLedger>,
}

pub(crate) fn parse(value: &preserves::IOValue) -> crate::failures::Result<Unbound> {
    let f = crate::collaboration_scope::codec::decode::fields(value, "collaboration-native-authority-v1", 1)?;
    if crate::collaboration_scope::codec::decode::string(&f[0])? != "operator-scope-authority" {
        return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Authority));
    }
    Ok(Unbound)
}

impl Unbound {
    pub(crate) fn bind(
        self,
        root: &crate::node_state::DirectoryRoot,
        profile: &crate::fabric_time::AdmittedTimeProfile,
        store: crate::collaboration_scope::Database,
    ) -> crate::failures::Result<Bound> {
        let bound = Bound {
            root: root.clone(),
            profile: profile.clone(),
            replay: std::rc::Rc::new(crate::collaboration_scope::NonceLedger::new(store)),
        };
        bound.trust()?;
        Ok(bound)
    }
}

impl Bound {
    pub(super) fn root(&self) -> &crate::node_state::DirectoryRoot {
        &self.root
    }
    pub(super) fn time_profile(&self) -> &crate::fabric_time::AdmittedTimeProfile {
        &self.profile
    }
    pub(super) fn replay(&self) -> std::rc::Rc<crate::collaboration_scope::NonceLedger> {
        self.replay.clone()
    }
    pub(super) fn reserve_probe(
        &self,
        intent: &str,
        credential: &Credential,
    ) -> crate::failures::Result<crate::collaboration_scope::RequestRef> {
        let value = crate::codec::record("collaboration-fresh-probe-v1", vec![
            crate::codec::string(intent),
            crate::codec::string(crate::codec::content_ref_from_bytes(credential.nonce.as_bytes())),
        ]);
        let hash = crate::codec::canonical_hash(&value)?;
        let key = crate::codec::canonical_hash(&crate::codec::record("collaboration-probe-reservation-v1", vec![
            crate::codec::string(&hash),
        ]))?;
        self.replay
            .reserve(crate::collaboration_scope::LogEntry {
                key_ref: &key,
                digest: &hash,
            })
            .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Replay))?;
        crate::collaboration_scope::RequestRef::new(hash)
            .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))
    }
    pub(super) fn trust(&self) -> crate::failures::Result<Trust> {
        let value = read_required(self.root(), "operator-scope-authority/current.preserves")?;
        classify(decode_trust(&value))
    }
    pub(super) fn credential(&self, effect: &str) -> crate::failures::Result<Credential> {
        crate::codec::validate_content_ref(effect)?;
        let digest = effect
            .strip_prefix("blake3:")
            .ok_or_else(|| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))?;
        let path = format!("operator-scope-authority/credentials/{digest}.preserves");
        classify(decode_credential(&read_required(self.root(), &path)?, effect))
    }
}

pub(super) struct Trust {
    pub reference: molten_core::nominal::RevocationRef,
    pub issuer: String,
    pub holder: String,
    pub keys: basalt::ucan::KeyResolutionContext,
    pub policies: Vec<String>,
    pub revocations: basalt::ucan::RevocationList,
    pub position: u64,
    pub unix_seconds: u64,
}
pub(super) struct Credential {
    pub read: crate::collaboration_scope::RequestRef,
    pub token: String,
    pub nonce: basalt::ucan::HolderInvocationNonce,
    pub signature: basalt::ucan::SignerSignature,
}
fn decode_trust(value: &preserves::IOValue) -> crate::failures::Result<Trust> {
    let f = crate::collaboration_scope::codec::decode::fields(value, "collaboration-operator-trust-v1", 8)?;
    let issuer = crate::collaboration_scope::codec::decode::string(&f[0])?;
    let holder = crate::collaboration_scope::codec::decode::string(&f[2])?;
    let keys = vec![key(&issuer, &f[1])?, key(&holder, &f[3])?];
    let policies = crate::collaboration_scope::codec::decode::items(&f[4], 6)?
        .iter()
        .map(crate::collaboration_scope::codec::decode::string)
        .collect::<crate::failures::Result<Vec<_>>>()?;
    if policies.is_empty() {
        return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Authority));
    }
    debug_assert_eq!(keys.len(), 2);
    debug_assert!(!policies.is_empty());
    let revoked = crate::collaboration_scope::codec::decode::items(&f[5], crate::collaboration_scope::MAX_OPERATIONS)?
        .iter()
        .map(|v| {
            let token = basalt::ucan::CompactToken::new(&crate::collaboration_scope::codec::decode::string(v)?)
                .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Authority))?;
            Ok(basalt::ucan::proof_reference(&token))
        })
        .collect::<crate::failures::Result<Vec<_>>>()?;
    Ok(Trust {
        reference: molten_core::nominal::RevocationRef::new(crate::codec::canonical_hash(value)?)
            .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))?,
        issuer,
        holder,
        keys: basalt::ucan::KeyResolutionContext::new(keys),
        policies,
        revocations: basalt::ucan::RevocationList::from_references(revoked),
        position: crate::collaboration_scope::codec::decode::integer(&f[6])?,
        unix_seconds: crate::collaboration_scope::codec::decode::integer(&f[7])?,
    })
}
fn decode_credential(value: &preserves::IOValue, effect: &str) -> crate::failures::Result<Credential> {
    let f = crate::collaboration_scope::codec::decode::fields(value, "collaboration-operator-credential-v1", 5)?;
    if crate::collaboration_scope::codec::decode::string(&f[0])? != effect {
        return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Authority));
    }
    Ok(Credential {
        read: crate::collaboration_scope::RequestRef::new(crate::collaboration_scope::codec::decode::string(&f[1])?)
            .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))?,
        token: crate::collaboration_scope::codec::decode::string(&f[2])?,
        nonce: basalt::ucan::HolderInvocationNonce::from_bytes(hex(
            &crate::collaboration_scope::codec::decode::string(&f[3])?,
        )?),
        signature: basalt::ucan::SignerSignature::from_bytes(hex(&crate::collaboration_scope::codec::decode::string(
            &f[4],
        )?)?),
    })
}
fn classify<T>(result: crate::failures::Result<T>) -> crate::failures::Result<T> {
    match result {
        Ok(value) => Ok(value),
        Err(crate::failures::Failure::InvalidHarness(message)) if message.starts_with("collaboration-scope/") => {
            Err(crate::failures::Failure::InvalidHarness(message))
        }
        Err(_) => Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain)),
    }
}
fn read_required(root: &crate::node_state::DirectoryRoot, path: &str) -> crate::failures::Result<preserves::IOValue> {
    let path = crate::node_state::RelativePath::parse(path)
        .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))?;
    match root.entry_kind(&path) {
        Ok(Some(crate::node_state::EntryKind::RegularFile)) => {}
        Ok(Some(_)) => return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain)),
        Ok(None) => return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Missing)),
        Err(_) => return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Uncertain)),
    }
    let bytes = root
        .read(&path, crate::collaboration_scope::MAX_RECORD_BYTES)
        .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Uncertain))?;
    crate::codec::parse_canonical_bytes(&bytes)
        .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))
}
fn key(did: &str, value: &preserves::IOValue) -> crate::failures::Result<basalt::ucan::Ed25519VerificationKey> {
    let did = basalt::ucan::IssuerDid::new(did)
        .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Authority))?;
    basalt::ucan::Ed25519VerificationKey::new(
        did,
        basalt::ucan::Ed25519PublicKey::from_bytes(hex(&crate::collaboration_scope::codec::decode::string(value)?)?),
    )
    .map_err(|_| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Authority))
}
fn hex<const N: usize>(value: &str) -> crate::failures::Result<[u8; N]> {
    if value.len() != N.saturating_mul(2) {
        return Err(crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain));
    }
    let mut bytes = [0; N];
    for (out, pair) in bytes.iter_mut().zip(value.as_bytes().chunks_exact(2)) {
        let digit = |v: u8| match v {
            b'0'..=b'9' => Some(v.saturating_sub(b'0')),
            b'a'..=b'f' => Some(v.saturating_sub(b'a').saturating_add(10)),
            _ => None,
        };
        *out = digit(pair[0])
            .zip(digit(pair[1]))
            .map(|(a, b)| a.saturating_mul(16).saturating_add(b))
            .ok_or_else(|| crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain))?;
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CURRENT: &str = "operator-scope-authority/current.preserves";

    fn fixture() -> (cap_tempfile::TempDir, crate::node_state::DirectoryRoot) {
        let temporary = cap_tempfile::tempdir(cap_std::ambient_authority()).expect("temporary authority root");
        let root = crate::node_state::DirectoryRoot::from_dir(temporary.try_clone().expect("clone authority root"));
        (temporary, root)
    }

    fn relative(value: &str) -> crate::node_state::RelativePath {
        crate::node_state::RelativePath::parse(value).expect("relative authority path")
    }

    fn domain() -> crate::failures::Failure {
        crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Domain)
    }

    #[test]
    fn source_cannot_select_credential_or_ambient_roots() {
        for path in [
            "../operator-scope-authority",
            "/etc/credentials",
            "source-artifact",
            "operator-scope-authority/credentials",
        ] {
            let value = crate::codec::record("collaboration-native-authority-v1", vec![crate::codec::string(path)]);
            assert!(parse(&value).is_err());
        }
    }

    #[test]
    fn independent_issuer_key_must_match_actual_did() {
        let issuer = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes([71; 32]);
        let holder = basalt::ucan::Ed25519InMemorySigner::from_seed_bytes([73; 32]);
        let did = basalt::ucan::TokenSigner::issuer(&issuer).expect("issuer");
        let other = basalt::ucan::TokenSigner::issuer(&holder).expect("holder");
        assert_ne!(did, other);
        // All-zero bytes are a different key from the independently rooted DID.
        assert!(key(did.as_str(), &crate::codec::string("00".repeat(32))).is_err());
    }

    #[test]
    fn signature_and_nonce_bytes_reject_noncanonical_or_wrong_length_inputs() {
        assert!(hex::<64>(&"00".repeat(63)).is_err());
        assert!(hex::<32>(&"AA".repeat(32)).is_err());
        assert!(hex::<32>(&"0g".repeat(32)).is_err());
        assert_eq!(hex::<32>(&"a5".repeat(32)).expect("canonical bytes"), [0xa5; 32]);
    }

    #[test]
    fn absent_value_reports_canonical_missing_denial() {
        let (_temporary, root) = fixture();
        let error = read_required(&root, CURRENT).expect_err("absent authority value");
        assert_eq!(error, crate::collaboration_scope::denied(crate::collaboration_scope::Denial::Missing));
    }

    #[test]
    fn malformed_value_reports_canonical_domain_denial() {
        let (_temporary, root) = fixture();
        root.create_dir_all(&relative("operator-scope-authority")).expect("authority parent");
        root.write(&relative(CURRENT), b"").expect("empty authority value");
        assert_eq!(read_required(&root, CURRENT).expect_err("malformed authority value"), domain());
    }

    #[test]
    fn directory_at_value_reports_canonical_domain_denial() {
        let (_temporary, root) = fixture();
        root.create_dir_all(&relative(CURRENT)).expect("directory authority value");
        assert_eq!(read_required(&root, CURRENT).expect_err("directory authority value"), domain());
    }

    #[test]
    fn valid_value_is_returned_byte_identically() {
        let (_temporary, root) = fixture();
        let value = crate::codec::record("collaboration-authority-fixture", vec![]);
        let bytes = crate::codec::canonical_bytes(&value).expect("canonical authority value");
        root.create_dir_all(&relative("operator-scope-authority")).expect("authority parent");
        root.write(&relative(CURRENT), &bytes).expect("valid authority value");
        let read = read_required(&root, CURRENT).expect("valid authority value");
        assert_eq!(crate::codec::canonical_bytes(&read).expect("canonical read"), bytes);
    }

    #[test]
    fn wrong_schema_credential_reports_canonical_domain_denial() {
        let (_temporary, root) = fixture();
        let value = crate::codec::record("invalid-scope-credential-v1", vec![]);
        let bytes = crate::codec::canonical_bytes(&value).expect("canonical credential value");
        let effect = format!("blake3:{}", "ab".repeat(32));
        let path = format!("operator-scope-authority/credentials/{}.preserves", &effect["blake3:".len()..]);
        root.create_dir_all(&relative("operator-scope-authority/credentials")).expect("credentials parent");
        root.write(&relative(&path), &bytes).expect("stored credential value");
        let stored = read_required(&root, &path).expect("stored credential value");
        match classify(decode_credential(&stored, &effect)) {
            Err(error) => assert_eq!(error, domain()),
            Ok(_) => panic!("wrong schema credential must be denied"),
        }
    }
}
