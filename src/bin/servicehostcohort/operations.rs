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
    let writes = [
        (
            FileTarget {
                path: "install-main.preserves",
                operation: "install",
            },
            vec![molten::codec::string(&main.group_id)],
        ),
        (
            FileTarget {
                path: "install-sibling.preserves",
                operation: "install",
            },
            vec![molten::codec::string(&sibling.group_id)],
        ),
        (
            FileTarget {
                path: "status.preserves",
                operation: "status",
            },
            Vec::new(),
        ),
        (
            FileTarget {
                path: "supervise.preserves",
                operation: "supervise",
            },
            vec![
                molten::codec::string(&main.group_id),
                molten::codec::string(&main.members[0].member_id),
                molten::codec::false_value(),
                molten::codec::string("retryable"),
            ],
        ),
    ];
    for (target, fields) in writes {
        write(root, target, fields)?;
    }
    debug_assert!(!main.group_id.is_empty());
    debug_assert!(!sibling.group_id.is_empty());
    publish_upgrade(root, bundle)?;
    root.write_new(
        &molten::node_state::RelativePath::parse("startup-selector.preserves")?,
        &molten::codec::canonical_bytes(&molten::codec::record("node-service-host-startup-v1", vec![
            molten::codec::string("admission.preserves"),
            molten::codec::u64_value(1),
        ]))?,
    )
}

fn publish_upgrade(
    root: &molten::node_state::DirectoryRoot,
    bundle: &molten::node_service_host::codec::Bundle,
) -> molten::failures::Result<()> {
    let replacement = bundle
        .replacements
        .first()
        .ok_or_else(|| super::invalid("authored cohort has no exact successor"))?;
    let replacement_ref = molten::codec::canonical_hash(&molten::codec::record("host-native-replacement-v1", vec![
        molten::codec::string(&replacement.service.executable.manifest_ref),
        molten::codec::string(&replacement.service.executable.executable_ref),
        molten::codec::string(&replacement.service.host_profile.profile_ref),
    ]))?;
    debug_assert!(!replacement_ref.is_empty());
    debug_assert!(!replacement.service.manifest.service_id.is_empty());
    write(
        root,
        FileTarget {
            path: "upgrade.preserves",
            operation: "upgrade",
        },
        vec![
            molten::codec::string(&replacement.service.manifest.service_id),
            molten::codec::string(replacement_ref),
        ],
    )
}

struct FileTarget<'a> {
    path: &'a str,
    operation: &'a str,
}

fn write(
    root: &molten::node_state::DirectoryRoot,
    target: FileTarget<'_>,
    fields: Vec<preserves::IOValue>,
) -> molten::failures::Result<()> {
    root.write_new(
        &molten::node_state::RelativePath::parse(target.path)?,
        &molten::codec::canonical_bytes(&preserves::IOValue::record(
            preserves::IOValue::symbol(format!("node-service-host-{}-v1", target.operation)),
            fields,
        ))?,
    )
}

pub(super) fn publish_counter(
    root: &molten::node_state::DirectoryRoot,
    actor: &molten::system_extension::RecoveryGroupDeclaration,
    delivery: &molten::system_extension::RecoveryGroupDeclaration,
) -> molten::failures::Result<()> {
    write(
        root,
        FileTarget {
            path: "install-main.preserves",
            operation: "install",
        },
        vec![molten::codec::string(&actor.group_id)],
    )?;
    write(
        root,
        FileTarget {
            path: "install-delivery.preserves",
            operation: "install",
        },
        vec![molten::codec::string(&delivery.group_id)],
    )?;
    write(
        root,
        FileTarget {
            path: "status.preserves",
            operation: "status",
        },
        Vec::new(),
    )?;
    debug_assert!(!actor.group_id.is_empty());
    debug_assert!(!delivery.group_id.is_empty());
    root.write_new(
        &molten::node_state::RelativePath::parse("startup-selector.preserves")?,
        &molten::codec::canonical_bytes(&molten::codec::record("node-service-host-startup-v1", vec![
            molten::codec::string("admission.preserves"),
            molten::codec::u64_value(1),
        ]))?,
    )
}
