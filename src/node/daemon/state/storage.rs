//! State-root authority, layout, receipt refs, and Preserves file I/O.

pub(in super::super) trait NodeStateAuthority {
    fn acquire_node_state_root(&self) -> crate::failures::Result<crate::node_state::DirectoryRoot>;
}

impl NodeStateAuthority for crate::node_state::DirectoryRoot {
    fn acquire_node_state_root(&self) -> crate::failures::Result<crate::node_state::DirectoryRoot> {
        Ok(self.clone())
    }
}

pub(in super::super) fn read_ledger_artifact<Root: NodeStateAuthority + ?Sized>(
    source: &Root,
    artifact_ref: &str,
) -> crate::failures::Result<preserves::IOValue> {
    let root = source.acquire_node_state_root()?;
    let ledger = root.ledger_store()?;
    crate::journal::read_artifact_with_root(&ledger, artifact_ref)
}

pub(in super::super) fn import_artifact<Root: NodeStateAuthority + ?Sized>(
    source: &Root,
    value: &preserves::IOValue,
) -> crate::failures::Result<String> {
    let root = source.acquire_node_state_root()?;
    let ledger = root.ledger_store()?;
    let imported = crate::journal::import_artifact_with_root(&ledger, value)?;
    let receipt_path = super::super::store::paths::node_leaf_path(super::super::store::paths::NodeLeaf {
        base: "receipts",
        leaf: &format!("ledger-import-{}.preserves", super::super::store::paths::ref_file_stem(&imported.artifact_ref)),
    })?;
    write_preserves(&root, &receipt_path, &imported.receipt_value)?;
    Ok(imported.artifact_ref)
}

pub(in super::super) fn index_receipt_refs<Root: ?Sized>(root: &Root) -> crate::failures::Result<Vec<String>> {
    let root_ref = state_root_profile_ref(root)?;
    let mut refs = Vec::with_capacity(crate::kernel::REQUIRED_RUNTIME_ADAPTERS.len());
    for name in crate::kernel::REQUIRED_RUNTIME_ADAPTERS {
        refs.push(local_ref("node-index-verify", crate::codec::FieldLabel(&format!("{root_ref}:{name}")))?);
    }
    Ok(refs)
}

pub(in super::super) fn resource_receipt_refs(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<Vec<String>> {
    Ok(vec![local_ref(
        "node-resource-profile",
        crate::codec::FieldLabel(&state_root_profile_ref(root)?),
    )?])
}

pub(in super::super) fn capability_receipt_refs(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<Vec<String>> {
    Ok(vec![local_ref(
        "node-authority-profile",
        crate::codec::FieldLabel(&state_root_profile_ref(root)?),
    )?])
}

pub(in super::super) fn profile_metadata_refs(
    root: &crate::node_state::DirectoryRoot,
) -> crate::failures::Result<Vec<String>> {
    let mut refs = vec![local_ref(
        "node-production-profile-metadata",
        crate::codec::FieldLabel(&format!(
            "{}:{}",
            crate::codec::PROD_OPS_DEPLOYMENT_PROFILE_SCHEMA,
            state_root_profile_ref(root)?
        )),
    )?];
    let profile_resolution = fixed_node_path(super::super::vocabulary::settings::PROFILE_RESOLUTION_FILE)?;
    if root.try_exists(&profile_resolution)? {
        let resolution_value = read_preserves(root, &profile_resolution)?;
        refs.extend(profile_resolution_metadata_refs(&resolution_value)?);
        refs.push(crate::codec::canonical_hash(&resolution_value)?);
    }
    Ok(refs)
}

fn profile_resolution_metadata_refs(value: &preserves::IOValue) -> crate::failures::Result<Vec<String>> {
    let fields = value
        .collect_simple_record("node-profile-config-resolution-v1", Some(9))
        .ok_or_else(|| crate::failures::Failure::invalid_harness("expected <node-profile-config-resolution-v1 ...>"))?;
    Ok(vec![super::super::records::fields::record_ref_string(&fields[3], "profile")?])
}

pub(in super::super) fn state_root_profile_ref<Root: ?Sized>(_root: &Root) -> crate::failures::Result<String> {
    local_ref("node-state-root-profile", crate::codec::FieldLabel("operator-selected-node-state-v1"))
}

pub(in super::super) fn local_ref(kind: &str, label: crate::codec::FieldLabel<'_>) -> crate::failures::Result<String> {
    crate::codec::canonical_hash(&crate::codec::record("node-daemon-local-ref-v1", vec![
        crate::codec::string(kind),
        crate::codec::string(label.as_str()),
    ]))
}

pub(in super::super) fn ensure_state_layout<Root: NodeStateAuthority + ?Sized>(
    source: &Root,
) -> crate::failures::Result<()> {
    source.acquire_node_state_root()?.create_layout()
}

pub(in super::super) fn validate_state_root(state_root: &std::path::Path) -> crate::failures::Result<()> {
    if state_root.as_os_str().is_empty() {
        return Err(crate::failures::Failure::invalid_harness("node daemon requires explicit state root"));
    }
    if state_root == std::path::Path::new(".") {
        return Err(crate::failures::Failure::invalid_harness(
            "node daemon state root cannot be ambient current directory",
        ));
    }
    Ok(())
}

pub(in super::super) fn validate_node_id(node_id: &str) -> crate::failures::Result<()> {
    if node_id.trim().is_empty() {
        Err(crate::failures::Failure::invalid_harness("node daemon id must not be empty"))
    } else {
        Ok(())
    }
}

pub(in super::super) fn fixed_node_path(value: &str) -> crate::failures::Result<crate::node_state::RelativePath> {
    crate::node_state::RelativePath::parse(value)
}

/// Writes an evidence record in place, without synchronization: a power cut within the page-cache
/// writeback window can leave it empty. Only for records no later start or serve run reads to
/// classify the previous run, admit a restart or bound a supervised serve run.
pub(in super::super) fn write_preserves(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    root.write(path, crate::codec::to_text(value)?.as_bytes())
}

/// Replaces a record a later start reads through a synchronized stage renamed onto the leaf, so a
/// power cut leaves the previous or the new whole record, never an empty one.
// r[impl molten.node.restart_record_publication]
pub(in super::super) fn publish_preserves(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    root.publish(path, crate::codec::to_text(value)?.as_bytes())
}

/// Creates a record a later start reads through a synchronized stage linked onto the leaf: a power
/// cut leaves it absent or whole, and an existing record is never replaced.
// r[impl molten.node.restart_record_publication]
pub(in super::super) fn publish_new_preserves(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
    value: &preserves::IOValue,
) -> crate::failures::Result<()> {
    root.publish_new(path, crate::codec::to_text(value)?.as_bytes())
}

/// Reads a record. An empty or undecodable record, as an in-place write cut by a power loss leaves
/// it, fails as a torn record naming its path, distinctly from a record that decodes.
// r[impl molten.node.restart_record_publication]
pub(in super::super) fn read_preserves(
    root: &crate::node_state::DirectoryRoot,
    path: &crate::node_state::RelativePath,
) -> crate::failures::Result<preserves::IOValue> {
    decode_preserves(&path.display(), root.read(path, crate::node_state::MAX_NODE_STATE_FILE_BYTES)?)
}

/// Decodes the bytes of the record at `path` as [`read_preserves`] does, naming a torn record.
// r[impl molten.node.restart_record_publication]
pub(in super::super) fn decode_preserves(
    path: &dyn std::fmt::Display,
    bytes: Vec<u8>,
) -> crate::failures::Result<preserves::IOValue> {
    if bytes.is_empty() {
        return Err(torn_record(path, "empty (0 bytes)"));
    }
    let length_bytes = bytes.len();
    let text = String::from_utf8(bytes).map_err(|error| {
        crate::failures::Failure::invalid_harness(format!(
            "torn node-state record {path}: undecodable ({length_bytes} bytes): not UTF-8: {error}"
        ))
    })?;
    crate::codec::parse_text(&text)
        .map_err(|error| torn_record(path, &format!("undecodable ({length_bytes} bytes): {error}")))
}

fn torn_record(path: &dyn std::fmt::Display, condition: &str) -> crate::failures::Failure {
    crate::failures::Failure::Preserves(format!("torn node-state record {path}: {condition}"))
}
