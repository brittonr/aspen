pub(super) fn identity(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Identity {
        shape,
        schema_ref,
        mode,
        brand_ref,
        out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("identity");
    };
    let shape = crate::app::shared::io::read_preserves_file(&shape)?;
    let value = molten::descriptor::identity_value(&molten::descriptor::IdentityInput {
        mode,
        schema_ref,
        shape,
        brand_ref,
        metadata_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "metadata",
            label: "identity",
        })?],
        policy_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "policy",
            label: "identity",
        })?],
        evidence_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "evidence",
            label: "identity",
        })?],
    })?;
    let identity = molten::descriptor::parse_identity(&value)?;
    debug_assert!(!identity.identity_ref.is_empty(), "parsed schema identity ref must be non-empty");
    debug_assert!(!identity.structural_fingerprint.is_empty(), "schema structural fingerprint must be non-empty");
    let receipt = molten::descriptor::admission_receipt_value(
        "fingerprint",
        &molten::descriptor::compatibility_decision_value(&molten::descriptor::CompatibilityInput {
            expected: identity.clone(),
            actual: identity.clone(),
            alias: None,
            migration_ref: None,
            policy_refs: identity.policy_refs.clone(),
            evidence_refs: identity.evidence_refs.clone(),
            deny_by_policy: false,
        })?,
    )?;
    crate::app::shared::io::write_file(&out, &molten::codec::to_text(&value)?)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "schema compatibility receipt", &receipt)?;
    println!(
        "schema identity ok identity={} schema={} fingerprint={} out={}",
        identity.identity_ref,
        identity.schema_ref,
        identity.structural_fingerprint,
        out.display()
    );
    Ok(())
}

pub(super) fn alias(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Alias {
        from_ref,
        to_ref,
        scope,
        out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("alias");
    };
    let value = molten::descriptor::alias_value(&molten::descriptor::AliasInput {
        from_schema_ref: from_ref,
        to_schema_ref: to_ref,
        scope,
        policy_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "policy",
            label: "alias",
        })?],
        evidence_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "evidence",
            label: "alias",
        })?],
    })?;
    let alias = molten::descriptor::parse_alias(&value)?;
    debug_assert!(!alias.alias_ref.is_empty(), "parsed schema alias ref must be non-empty");
    debug_assert!(!alias.from_schema_ref.is_empty(), "schema alias source ref must be non-empty");
    let expected = local_unique_schema_identity(&alias.to_schema_ref)?;
    let actual = local_unique_schema_identity(&alias.from_schema_ref)?;
    let compatibility = molten::descriptor::compatibility_decision_value(&molten::descriptor::CompatibilityInput {
        expected,
        actual,
        alias: Some(alias.clone()),
        migration_ref: None,
        policy_refs: alias.policy_refs.clone(),
        evidence_refs: alias.evidence_refs.clone(),
        deny_by_policy: false,
    })?;
    let receipt = molten::descriptor::admission_receipt_value("alias-admit", &compatibility)?;
    crate::app::shared::io::write_file(&out, &molten::codec::to_text(&value)?)?;
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "schema compatibility receipt", &receipt)?;
    println!(
        "schema alias ok alias={} from={} to={} out={}",
        alias.alias_ref,
        alias.from_schema_ref,
        alias.to_schema_ref,
        out.display()
    );
    Ok(())
}

pub(super) fn compat(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Compat {
        expected_identity,
        actual_identity,
        alias,
        migration_ref,
        out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("compat");
    };
    let expected =
        molten::descriptor::parse_identity(&crate::app::shared::io::read_preserves_file(&expected_identity)?)?;
    let actual = molten::descriptor::parse_identity(&crate::app::shared::io::read_preserves_file(&actual_identity)?)?;
    let alias = alias
        .as_ref()
        .map(|path| {
            crate::app::shared::io::read_preserves_file(path).and_then(|value| molten::descriptor::parse_alias(&value))
        })
        .transpose()?;
    let compatibility = molten::descriptor::compatibility_decision_value(&molten::descriptor::CompatibilityInput {
        expected,
        actual,
        alias,
        migration_ref,
        policy_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "policy",
            label: "compat",
        })?],
        evidence_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "evidence",
            label: "compat",
        })?],
        deny_by_policy: false,
    })?;
    let parsed = molten::descriptor::parse_admission(&compatibility)?;
    debug_assert!(!parsed.decision.is_empty(), "schema compatibility decision must be non-empty");
    debug_assert!(!parsed.compatibility_ref.is_empty(), "schema compatibility ref must be non-empty");
    let receipt = molten::descriptor::admission_receipt_value("compatibility", &compatibility)?;
    if let Some(path) = out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&compatibility)?)?;
    } else {
        println!("{}", molten::codec::to_text(&compatibility)?);
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "schema compatibility receipt", &receipt)?;
    eprintln!("schema compat ok decision={} compatibility={}", parsed.decision, parsed.compatibility_ref);
    Ok(())
}

pub(super) fn search_fingerprint(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::SearchFingerprint { registry, fingerprint } = command else {
        return dispatch_mismatch("search-fingerprint");
    };
    for identity in molten::descriptor::search_registry_by_fingerprint(&registry, &fingerprint)? {
        println!("{} {} {}", identity.identity_ref, identity.schema_ref, identity.mode);
    }
    Ok(())
}

fn local_unique_schema_identity(schema_ref: &str) -> molten::failures::Result<molten::descriptor::Identity> {
    let shape = molten::codec::record("shape", vec![molten::codec::string("any-preserves")]);
    let value = molten::descriptor::identity_value(&molten::descriptor::IdentityInput {
        mode: molten::descriptor::MODE_UNIQUE.to_string(),
        schema_ref: schema_ref.to_string(),
        shape,
        brand_ref: None,
        metadata_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "metadata",
            label: schema_ref,
        })?],
        policy_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "policy",
            label: schema_ref,
        })?],
        evidence_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "evidence",
            label: schema_ref,
        })?],
    })?;
    let identity = molten::descriptor::parse_identity(&value)?;
    debug_assert_eq!(identity.schema_ref, schema_ref, "local identity must preserve schema_ref");
    debug_assert_eq!(identity.mode, molten::descriptor::MODE_UNIQUE, "local identity must use unique mode");
    Ok(identity)
}

fn dispatch_mismatch(command: &str) -> molten::failures::Result<()> {
    Err(molten::failures::Failure::invalid_harness(format!("schema {command} dispatch mismatch")))
}
