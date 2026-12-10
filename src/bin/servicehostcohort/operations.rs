pub(super) fn publish(
    root: &molten::node_state::DirectoryRoot,
    bundle: &molten::node_service_host::codec::Bundle,
) -> molten::failures::Result<()> {
    let main = bundle
        .services
        .first()
        .and_then(|service| service.manifest.recovery_group.as_ref())
        .ok_or_else(|| super::invalid("authored cohort has no primary recovery group"))?;
    let sibling = bundle
        .services
        .last()
        .and_then(|service| service.manifest.recovery_group.as_ref())
        .ok_or_else(|| super::invalid("authored cohort has no sibling recovery group"))?;
    write(root, "install-main.preserves", "install", vec![molten::codec::string(&main.group_id)])?;
    write(root, "install-sibling.preserves", "install", vec![molten::codec::string(&sibling.group_id)])?;
    write(root, "status.preserves", "status", Vec::new())?;
    write(root, "supervise.preserves", "supervise", vec![
        molten::codec::string(&main.group_id),
        molten::codec::string(&main.members[0].member_id),
        molten::codec::bool_value(false),
        molten::codec::string("retryable"),
    ])?;
    let replacement = bundle
        .replacements
        .first()
        .ok_or_else(|| super::invalid("authored cohort has no exact successor"))?;
    let replacement_ref = molten::codec::canonical_hash(&molten::codec::record("host-native-replacement-v1", vec![
        molten::codec::string(&replacement.service.executable.manifest_ref),
        molten::codec::string(&replacement.service.executable.executable_ref),
        molten::codec::string(&replacement.service.host_profile.profile_ref),
    ]))?;
    write(root, "upgrade.preserves", "upgrade", vec![
        molten::codec::string(&replacement.service.manifest.service_id),
        molten::codec::string(replacement_ref),
    ])?;
    root.write_new(
        &molten::node_state::RelativePath::parse("startup-selector.preserves")?,
        &molten::codec::canonical_bytes(&molten::codec::record("node-service-host-startup-v1", vec![
            molten::codec::string("admission.preserves"),
            molten::codec::u64_value(1),
        ]))?,
    )
}

fn write(
    root: &molten::node_state::DirectoryRoot,
    path: &str,
    operation: &str,
    fields: Vec<preserves::IOValue>,
) -> molten::failures::Result<()> {
    root.write_new(
        &molten::node_state::RelativePath::parse(path)?,
        &molten::codec::canonical_bytes(&preserves::IOValue::record(
            preserves::IOValue::symbol(format!("node-service-host-{operation}-v1")),
            fields,
        ))?,
    )
}

pub(super) fn publish_counter(
    root: &molten::node_state::DirectoryRoot,
    actor: &molten::system_extension::RecoveryGroupDeclaration,
    delivery: &molten::system_extension::RecoveryGroupDeclaration,
) -> molten::failures::Result<()> {
    write(root, "install-main.preserves", "install", vec![molten::codec::string(&actor.group_id)])?;
    write(root, "install-delivery.preserves", "install", vec![molten::codec::string(&delivery.group_id)])?;
    write(root, "status.preserves", "status", Vec::new())?;
    root.write_new(
        &molten::node_state::RelativePath::parse("startup-selector.preserves")?,
        &molten::codec::canonical_bytes(&molten::codec::record("node-service-host-startup-v1", vec![
            molten::codec::string("admission.preserves"),
            molten::codec::u64_value(1),
        ]))?,
    )
}
