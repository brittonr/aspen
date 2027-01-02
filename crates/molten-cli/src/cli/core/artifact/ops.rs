pub(super) fn install(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Install {
        payload,
        registry,
        kind,
        dependencies,
        schema_refs,
        effect_manifest_ref,
        artifact_out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("install");
    };
    let payload = crate::app::shared::io::read_preserves_file(&payload)?;
    let schemas = if schema_refs.is_empty() {
        vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "schema",
            label: &kind,
        })?]
    } else {
        schema_refs
    };
    let install = molten::objects::install_artifact(&registry, &molten::objects::ArtifactInstallInput {
        kind: kind.clone(),
        payload,
        schema_refs: schemas,
        dependency_refs: dependencies,
        effect_manifest_ref,
        policy_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "policy",
            label: &kind,
        })?],
        evidence_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "evidence",
            label: &kind,
        })?],
        installer_ref: super::io::local_ref(super::io::LocalRefInput {
            kind: "installer",
            label: &kind,
        })?,
        capability_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "capability",
            label: &kind,
        })?],
    })?;
    debug_assert!(!install.artifact_ref.is_empty(), "installed artifact ref must be non-empty");
    debug_assert!(!install.artifact.kind.is_empty(), "installed artifact kind must be non-empty");
    if let Some(path) = artifact_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&install.artifact.value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "artifact receipt", &install.receipt_value)?;
    println!(
        "artifact install {} artifact={} kind={} registry={}",
        install.decision,
        install.artifact_ref,
        install.artifact.kind,
        registry.display()
    );
    Ok(())
}

pub(super) fn list(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::List { registry, kind } = command else {
        return dispatch_mismatch("list");
    };
    for artifact in molten::objects::list_entries(&registry, kind.as_deref())? {
        println!("{} {}", artifact.artifact_ref, artifact.kind);
    }
    Ok(())
}

pub(super) fn view(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::View {
        artifact_ref,
        registry,
        payload,
    } = command
    else {
        return dispatch_mismatch("view");
    };
    if payload {
        println!("{}", molten::codec::to_text(&molten::objects::read_payload(&registry, &artifact_ref)?)?);
    } else {
        let artifact = molten::objects::read_artifact(&registry, &artifact_ref)?;
        println!("{}", molten::codec::to_text(&artifact.value)?);
    }
    Ok(())
}

pub(super) fn name_set(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::NameSet {
        registry,
        kind,
        name,
        artifact_ref,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("name-set");
    };
    let policy_refs = [super::io::local_ref(super::io::LocalRefInput {
        kind: "policy",
        label: &name,
    })?];
    let evidence_refs = [super::io::local_ref(super::io::LocalRefInput {
        kind: "evidence",
        label: &name,
    })?];
    let pointer = molten::objects::set_name_pointer(&registry, &molten::objects::SetNamePointerInput {
        pointer_kind: &kind,
        name: &name,
        artifact_ref: &artifact_ref,
        policy_refs: &policy_refs,
        evidence_refs: &evidence_refs,
    })?;
    debug_assert!(!pointer.pointer_ref.is_empty(), "name pointer ref must be non-empty");
    debug_assert_eq!(pointer.artifact_ref, artifact_ref, "name pointer must target requested artifact");
    let receipt = molten::objects::read_receipt(&registry, &pointer.receipt_ref)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "artifact receipt", &receipt.value)?;
    println!(
        "artifact name-set ok kind={} name={} artifact={} pointer={}",
        pointer.pointer_kind, pointer.name, pointer.artifact_ref, pointer.pointer_ref
    );
    Ok(())
}

pub(super) fn name_show(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::NameShow { registry, kind, name } = command else {
        return dispatch_mismatch("name-show");
    };
    let pointer = molten::objects::read_name_pointer(&registry, molten::objects::NamePointerKey {
        pointer_kind: &kind,
        name: &name,
    })?
    .ok_or_else(|| molten::failures::Failure::invalid_harness(format!("artifact pointer {kind}:{name} not found")))?;
    println!("{} {} {}", pointer.pointer_kind, pointer.name, pointer.artifact_ref);
    Ok(())
}

pub(super) fn deps(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Deps { artifact_ref, registry } = command else {
        return dispatch_mismatch("deps");
    };
    for dependency in molten::objects::direct_dependencies(&registry, &artifact_ref)? {
        println!("{dependency}");
    }
    Ok(())
}

pub(super) fn closure(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Closure {
        artifact_ref,
        registry,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("closure");
    };
    let closure = molten::objects::dependency_closure(&registry, &[artifact_ref])?;
    debug_assert!(!closure.closure_hash.is_empty(), "closure hash must be non-empty");
    debug_assert!(
        !closure.closure_refs.is_empty() || !closure.missing_refs.is_empty(),
        "closure must report resolved or missing refs"
    );
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "artifact receipt", &closure.receipt_value)?;
    for reference in &closure.closure_refs {
        println!("{reference}");
    }
    if !closure.missing_refs.is_empty() {
        eprintln!("missing dependencies: {}", closure.missing_refs.join(","));
    }
    eprintln!("artifact closure {} refs={}", closure.closure_hash, closure.closure_refs.len());
    Ok(())
}

pub(super) fn impact(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Impact {
        artifact_ref,
        registry,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("impact");
    };
    let impact = molten::objects::impact(&registry, &[artifact_ref])?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "artifact receipt", &impact.receipt_value)?;
    for reference in &impact.impacted_refs {
        println!("{reference}");
    }
    eprintln!("artifact impact {} refs={}", impact.impact_hash, impact.impacted_refs.len());
    Ok(())
}

pub(super) fn index_rebuild(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::IndexRebuild { registry, receipt_out } = command else {
        return dispatch_mismatch("index-rebuild");
    };
    let rebuild = molten::objects::rebuild_index(&registry)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "artifact receipt", &rebuild.receipt_value)?;
    println!(
        "artifact index-rebuild ok artifacts={} names={} registry={}",
        rebuild.artifacts,
        rebuild.names,
        registry.display()
    );
    Ok(())
}

fn dispatch_mismatch(command: &str) -> molten::failures::Result<()> {
    Err(molten::failures::Failure::invalid_harness(format!("artifact {command} dispatch mismatch")))
}
