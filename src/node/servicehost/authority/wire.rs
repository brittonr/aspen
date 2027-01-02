//! Canonical operator trust and exact-invocation credential producer contract.

pub struct Trust {
    pub issuer: String,
    pub issuer_key: [u8; 32],
    pub holder: String,
    pub holder_key: [u8; 32],
    pub policy: String,
    pub not_before: u64,
    pub expires: u64,
    pub revoked: Vec<[u8; 32]>,
}

pub struct Credential {
    pub token: String,
    pub nonce: [u8; 32],
    pub signature: [u8; 64],
    pub proofs: Vec<String>,
}

pub fn encode_trust(input: &Trust) -> crate::failures::Result<Vec<u8>> {
    crate::codec::canonical_bytes(&crate::codec::record("node-service-host-trust-v1", vec![
        crate::codec::string(&input.issuer),
        preserves::IOValue::bytes(input.issuer_key),
        crate::codec::string(&input.holder),
        preserves::IOValue::bytes(input.holder_key),
        crate::codec::string(&input.policy),
        crate::codec::u64_value(input.not_before),
        crate::codec::u64_value(input.expires),
        crate::codec::sequence(input.revoked.iter().map(|value| preserves::IOValue::bytes(*value)).collect()),
    ]))
}

pub fn decode_trust(bytes: &[u8]) -> crate::failures::Result<Trust> {
    let value = crate::codec::strict_canonical_decode(bytes)?.value;
    let f = crate::codec::simple_record_fields(&value, "node-service-host-trust-v1", 8)?;
    let revoked = crate::codec::required_sequence_field(&f[7], "revoked")?;
    if revoked.len() > 4096 {
        return Err(invalid());
    }
    let result = Trust {
        issuer: text(&f[0], 1024)?,
        issuer_key: fixed(&f[1])?,
        holder: text(&f[2], 1024)?,
        holder_key: fixed(&f[3])?,
        policy: text(&f[4], 65536)?,
        not_before: integer(&f[5])?,
        expires: integer(&f[6])?,
        revoked: revoked.iter().map(fixed).collect::<crate::failures::Result<_>>()?,
    };
    if result.not_before >= result.expires {
        return Err(invalid());
    }
    debug_assert!(result.not_before < result.expires);
    debug_assert!(result.revoked.len() <= 4096);
    Ok(result)
}

pub fn encode_credential(input: &Credential) -> crate::failures::Result<Vec<u8>> {
    crate::codec::canonical_bytes(&crate::codec::record("node-service-host-credential-v1", vec![
        crate::codec::string(&input.token),
        preserves::IOValue::bytes(input.nonce),
        preserves::IOValue::bytes(input.signature),
        crate::codec::sequence(input.proofs.iter().map(crate::codec::string).collect()),
    ]))
}

pub fn decode_credential(bytes: &[u8]) -> crate::failures::Result<Credential> {
    let value = crate::codec::strict_canonical_decode(bytes)?.value;
    let f = crate::codec::simple_record_fields(&value, "node-service-host-credential-v1", 4)?;
    let proofs = crate::codec::required_sequence_field(&f[3], "proofs")?;
    if proofs.len() > 32 {
        return Err(invalid());
    }
    Ok(Credential {
        token: text(&f[0], 65536)?,
        nonce: fixed(&f[1])?,
        signature: fixed(&f[2])?,
        proofs: proofs.iter().map(|v| text(v, 65536)).collect::<crate::failures::Result<_>>()?,
    })
}

fn text(value: &preserves::Value<preserves::IOValue>, maximum: usize) -> crate::failures::Result<String> {
    let text = crate::codec::required_string_field(value, "authority text")?;
    if text.is_empty() || text.len() > maximum {
        return Err(invalid());
    }
    Ok(text)
}

fn fixed<const N: usize>(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<[u8; N]> {
    value.as_bytestring().ok_or_else(invalid)?.as_ref().try_into().map_err(|_| invalid())
}

fn integer(value: &preserves::Value<preserves::IOValue>) -> crate::failures::Result<u64> {
    value.as_u64().ok_or_else(invalid)?.map_err(|_| invalid())
}

fn invalid() -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness("invalid service host authority wire artifact")
}
