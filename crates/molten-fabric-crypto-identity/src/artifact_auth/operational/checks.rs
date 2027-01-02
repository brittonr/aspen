use super::*;

pub(super) struct LabeledRef<'a> {
    pub label: &'a str,
    pub value: &'a str,
}

pub(super) fn require_blake3_ref(input: LabeledRef<'_>) -> molten_node_host::error::Result<()> {
    let Some(digest) = input.value.strip_prefix("blake3:") else {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth {} ref must use blake3",
            input.label
        )));
    };
    if digest.len() != BLAKE3_HEX_CHARS
        || !digest.bytes().all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(molten_node_host::error::Failure::invalid_harness(format!(
            "artifact-auth {} ref is malformed",
            input.label
        )));
    }
    Ok(())
}

pub(super) fn require_receipts_namespace(
    namespace: &molten_node_host::node_state::Scope,
) -> molten_node_host::error::Result<()> {
    if namespace.kind() != molten_node_host::node_state::NamespaceKind::Receipts {
        return Err(molten_node_host::error::Failure::invalid_harness(
            "artifact-auth operational receipts require receipts namespace",
        ));
    }
    Ok(())
}
