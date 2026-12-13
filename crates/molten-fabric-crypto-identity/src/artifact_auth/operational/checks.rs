use super::*;

pub(super) fn require_blake3_ref(label: &str, value: &str) -> molten_node_host::error::Result<()> {
    let Some(digest) = value.strip_prefix("blake3:") else {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth {label} ref must use blake3"
        )));
    };
    if digest.len() != BLAKE3_HEX_CHARS
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth {label} ref is malformed"
        )));
    }
    Ok(())
}
