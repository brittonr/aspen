//! The operator identity a production approval must be signed by, compiled in from
//! `config/consensus-production-admission/operators.ncl`. The policy check proves the single
//! `operator_id` and `public_key_hex` lines read here are the values Nickel evaluates.

const OPERATORS_NCL: &str =
    include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/config/consensus-production-admission/operators.ncl"));
const OPERATOR_ID_FIELD: &str = "operator_id";
const PUBLIC_KEY_FIELD: &str = "public_key_hex";

/// An ed25519 operator identity: approvals carrying `operator_id` must verify under `public_key`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalOperator {
    pub operator_id: String,
    pub public_key: ed25519_dalek::VerifyingKey,
}

/// The production approval operator pinned in the Aspen source tree.
// r[impl molten.fabric_consistency.production_admission_decision]
pub fn pinned_approval_operator() -> crate::error::Result<ApprovalOperator> {
    approval_operator_from_ncl(OPERATORS_NCL)
}

/// Read the one `operator_id = "..."` and `public_key_hex = "..."` line of an operators file.
pub fn approval_operator_from_ncl(source: &str) -> crate::error::Result<ApprovalOperator> {
    let operator_id = single_string_field(source, OPERATOR_ID_FIELD)?;
    let key_hex = single_string_field(source, PUBLIC_KEY_FIELD)?;
    let is_lower_hex = key_hex.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
    if operator_id.is_empty() || !is_lower_hex {
        return Err(invalid("production approval operator pin is malformed"));
    }
    let mut key = [0_u8; ed25519_dalek::PUBLIC_KEY_LENGTH];
    hex::decode_to_slice(key_hex, &mut key).map_err(|_| invalid("production approval operator key is not 32 bytes"))?;
    let public_key = ed25519_dalek::VerifyingKey::from_bytes(&key)
        .map_err(|_| invalid("production approval operator key is not an ed25519 point"))?;
    Ok(ApprovalOperator {
        operator_id: operator_id.to_owned(),
        public_key,
    })
}

fn single_string_field<'a>(source: &'a str, field: &str) -> crate::error::Result<&'a str> {
    let prefix = format!("{field} = \"");
    let mut values = source
        .lines()
        .filter_map(|line| line.trim().strip_prefix(prefix.as_str()))
        .map(|rest| rest.strip_suffix("\","));
    match (values.next(), values.next()) {
        (Some(Some(value)), None) => Ok(value),
        _ => Err(invalid("production approval operator pin must name each field on exactly one line")),
    }
}

fn invalid(message: &str) -> crate::error::Failure {
    crate::error::Failure::invalid_harness(message)
}
