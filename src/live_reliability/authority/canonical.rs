#[octet::sealed_enum]
enum Frame<'a> {
    Visit(&'a serde_json::Value),
    Array(usize),
    Field(&'a str),
    Object(usize),
}

pub fn value(input: &serde_json::Value) -> crate::failures::Result<preserves::IOValue> {
    let mut work = Vec::with_capacity(16);
    work.push(Frame::Visit(input));
    let mut out = Vec::with_capacity(16);
    while let Some(frame) = work.pop() {
        match frame {
            Frame::Visit(node) => push_visit(node, &mut work, &mut out)?,
            Frame::Array(count) => {
                let start = out.len().saturating_sub(count);
                let fields = out.split_off(start);
                out.push(crate::codec::record("array", fields));
            }
            Frame::Field(key) => {
                let item = out.pop().ok_or_else(|| super::denied("canonical field value missing"))?;
                out.push(crate::codec::record("field", vec![crate::codec::string(key), item]));
            }
            Frame::Object(count) => {
                let start = out.len().saturating_sub(count);
                let fields = out.split_off(start);
                out.push(crate::codec::record("object", fields));
            }
        }
    }
    debug_assert!(work.is_empty());
    debug_assert_eq!(out.len(), 1);
    out.pop().ok_or_else(|| super::denied("canonical payload missing"))
}

fn push_visit<'a>(
    node: &'a serde_json::Value,
    work: &mut Vec<Frame<'a>>,
    out: &mut Vec<preserves::IOValue>,
) -> crate::failures::Result<()> {
    match node {
        serde_json::Value::Null => out.push(crate::codec::record("null", vec![])),
        serde_json::Value::Bool(v) => out
            .push(crate::codec::record("boolean", vec![crate::codec::bool_value(crate::codec::BooleanAtom::from(*v))])),
        serde_json::Value::Number(v) => {
            let integer = v
                .as_i64()
                .map(preserves::IOValue::new)
                .or_else(|| v.as_u64().map(preserves::IOValue::new))
                .ok_or_else(|| super::denied("coordination canonical payload forbids floating point"))?;
            out.push(crate::codec::record("integer", vec![integer]));
        }
        serde_json::Value::String(v) => out.push(crate::codec::record("string", vec![crate::codec::string(v)])),
        serde_json::Value::Array(v) => {
            work.push(Frame::Array(v.len()));
            work.extend(v.iter().rev().map(Frame::Visit));
        }
        serde_json::Value::Object(v) => {
            let sorted: std::collections::BTreeMap<_, _> = v.iter().collect();
            work.push(Frame::Object(sorted.len()));
            for (k, val) in sorted.into_iter().rev() {
                work.push(Frame::Field(k.as_str()));
                work.push(Frame::Visit(val));
            }
        }
    }
    debug_assert!(!work.is_empty() || !out.is_empty());
    debug_assert!(work.capacity() >= work.len());
    Ok(())
}

pub fn identity<T: serde::Serialize>(purpose: &str, payload: &T) -> crate::failures::Result<String> {
    let json = serde_json::to_value(payload).map_err(|e| super::denied(e.to_string()))?;
    crate::codec::canonical_hash(&crate::codec::record("molten-coordination-authority-v1", vec![
        crate::codec::string(purpose),
        value(&json)?,
    ]))
}

fn statement<T: serde::Serialize>(
    purpose: &str,
    payload: &T,
    key: &iroh::PublicKey,
) -> crate::failures::Result<artifact_auth_core::ArtifactStatement> {
    let digest = identity(purpose, payload)?;
    let digest_hex = digest.trim_start_matches("blake3:");
    debug_assert!(!purpose.is_empty());
    debug_assert!(!digest_hex.is_empty());
    let reference = artifact_auth_core::ArtifactRef {
        profile: "molten-coordination-canonical-preserves-v1".into(),
        algorithm: artifact_auth_core::ALGORITHM_BLAKE3.into(),
        digest_hex: digest_hex.into(),
    };
    Ok(artifact_auth_core::ArtifactStatement {
        schema: artifact_auth_core::STATEMENT_SCHEMA_V1.into(),
        scope: artifact_auth_core::AuthenticationScope {
            domain: "onix.molten.experimental-coordination.v1".into(),
            purpose: purpose.into(),
            profile_id: "molten-coordination-canonical-preserves-v1".into(),
            subject: reference.clone(),
            parents: vec![],
            verifier_context: reference,
        },
        producer_id: "explicit-coordination-operator".into(),
        key_id: key.to_string(),
        key_identity: artifact_auth_ed25519::public_key_identity(key.as_bytes()),
    })
}

pub fn sign<T: serde::Serialize>(
    purpose: &str,
    payload: &T,
    key: &iroh::SecretKey,
) -> crate::failures::Result<Vec<u8>> {
    let statement = statement(purpose, payload, &key.public())?;
    let bytes = artifact_auth_core::canonical_statement_bytes(&statement)
        .map_err(|_| super::denied("invalid coordination signing statement"))?;
    Ok(key.sign(&bytes).to_bytes().to_vec())
}

#[derive(Clone, Copy)]
pub struct VerificationTarget<'a> {
    pub purpose: &'a str,
    pub public_key: &'a str,
}

pub fn verify<T: serde::Serialize>(
    target: VerificationTarget<'_>,
    payload: &T,
    signature: &[u8],
) -> crate::failures::Result<()> {
    let key: iroh::PublicKey =
        target.public_key.parse().map_err(|_| super::denied("invalid coordination public key"))?;
    let statement = statement(target.purpose, payload, &key)?;
    if artifact_auth_ed25519::verify_statement(&statement, key.as_bytes(), signature)
        .failure_code
        .is_some()
    {
        return Err(super::denied("coordination signature rejected"));
    }
    Ok(())
}
