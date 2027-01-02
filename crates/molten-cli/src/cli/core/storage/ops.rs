pub(super) fn put(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Put {
        value,
        store,
        namespace,
        key,
        schema_ref,
        producer_ref,
        ref_out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("put");
    };
    let value = crate::app::shared::io::read_preserves_file(&value)?;
    let producer_ref = match producer_ref {
        Some(producer_ref) => producer_ref,
        None => super::io::local_ref(super::io::LocalRefInput {
            kind: "producer",
            namespace: &namespace,
            key: &key,
        })?,
    };
    let admission = molten::cells::Admission::local_fixture(&format!("cli:{namespace}:{key}"));
    let put = molten::cells::put_value(&store, &molten::cells::PutInput {
        namespace: namespace.clone(),
        key: key.clone(),
        schema_ref,
        value,
        producer_ref,
        policy_refs: vec![admission.policy_ref.clone()],
        evidence_refs: admission.evidence_refs.clone(),
        admission,
    })?;
    debug_assert!(!put.storage_ref.is_empty(), "storage put ref must be non-empty");
    debug_assert!(!put.value_ref.is_empty(), "storage put value ref must be non-empty");
    if let Some(path) = ref_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&put.typed_ref_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "typed storage receipt", &put.receipt_value)?;
    println!(
        "storage put ok namespace={} key={} storage_ref={} schema_ref={} value_ref={} store={}",
        namespace,
        key,
        put.storage_ref,
        put.schema_ref,
        put.value_ref,
        store.display()
    );
    Ok(())
}

pub(super) fn get(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Get {
        store,
        namespace,
        key,
        schema_ref,
        migration_recipe,
        out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("get");
    };
    let admission = molten::cells::Admission::local_fixture(&format!("cli:{namespace}:{key}"));
    let get = if let Some(migration_recipe) = migration_recipe.as_ref() {
        let expected_schema_ref = schema_ref.as_deref().ok_or_else(|| {
            molten::failures::Failure::invalid_harness("storage get --migration-recipe requires --schema-ref target")
        })?;
        let recipe_value = crate::app::shared::io::read_preserves_file(migration_recipe)?;
        molten::cells::get_value_with_migration(molten::cells::MigrationGetInput {
            root: &store,
            namespace: &namespace,
            key: &key,
            expected_schema_ref,
            migration_recipe_value: &recipe_value,
            admission: &admission,
        })?
    } else {
        molten::cells::get_value(molten::cells::GetValueInput {
            root: &store,
            namespace: &namespace,
            key: &key,
            expected_schema_ref: schema_ref.as_deref(),
            admission: &admission,
        })?
    };
    let text = molten::codec::to_text(&get.value)?;
    debug_assert!(!get.storage_ref.is_empty(), "storage get ref must be non-empty");
    debug_assert!(!text.is_empty(), "encoded storage value must be non-empty");
    if let Some(path) = out.as_ref() {
        crate::app::shared::io::write_file(path, &text)?;
    } else {
        println!("{text}");
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "typed storage receipt", &get.receipt_value)?;
    eprintln!(
        "storage get ok namespace={} key={} storage_ref={} schema_ref={} store={}",
        namespace,
        key,
        get.storage_ref,
        get.typed_ref.schema_ref,
        store.display()
    );
    Ok(())
}

pub(super) fn recipe(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Recipe {
        source_schema_ref,
        target_schema_ref,
        transformer_ref,
        transformer_kind,
        mode,
        out,
    } = command
    else {
        return dispatch_mismatch("recipe");
    };
    let recipe = molten::cells::migration_recipe_value(&molten::cells::MigrationRecipeInput {
        source_schema_ref,
        target_schema_ref,
        transformer_ref,
        transformer_kind,
        mode,
        policy_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "migration-policy",
            namespace: "recipe",
            key: "policy",
        })?],
        evidence_refs: vec![super::io::local_ref(super::io::LocalRefInput {
            kind: "migration-evidence",
            namespace: "recipe",
            key: "evidence",
        })?],
    })?;
    let text = molten::codec::to_text(&recipe)?;
    let recipe_ref = molten::codec::canonical_hash(&recipe)?;
    debug_assert!(!text.is_empty(), "encoded migration recipe must be non-empty");
    debug_assert!(!recipe_ref.is_empty(), "migration recipe hash must be non-empty");
    crate::app::shared::io::write_file(&out, &text)?;
    println!("storage recipe ok recipe_ref={} out={}", recipe_ref, out.display());
    Ok(())
}

pub(super) fn migrate(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Migrate {
        recipe,
        store,
        namespace,
        key,
        ref_out,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("migrate");
    };
    let recipe = crate::app::shared::io::read_preserves_file(&recipe)?;
    let admission = molten::cells::Admission::local_fixture(&format!("cli:{namespace}:{key}"));
    let migrated = molten::cells::migrate_value(molten::cells::MigrateValueInput {
        root: &store,
        namespace: &namespace,
        key: &key,
        migration_recipe_value: &recipe,
        admission: &admission,
    })?;
    debug_assert!(!migrated.new_storage_ref.is_empty(), "migrated storage ref must be non-empty");
    debug_assert!(!migrated.recipe_ref.is_empty(), "migrated recipe ref must be non-empty");
    if let Some(path) = ref_out.as_ref() {
        crate::app::shared::io::write_file(path, &molten::codec::to_text(&migrated.typed_ref_value)?)?;
    }
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "typed storage receipt", &migrated.receipt_value)?;
    println!(
        "storage migrate ok namespace={} key={} old_ref={} new_ref={} recipe={} store={}",
        namespace,
        key,
        migrated.old_storage_ref,
        migrated.new_storage_ref,
        migrated.recipe_ref,
        store.display()
    );
    Ok(())
}

pub(super) fn verify(command: super::Command) -> molten::failures::Result<()> {
    let super::Command::Verify {
        storage_ref,
        store,
        schema_ref,
        receipt_out,
    } = command
    else {
        return dispatch_mismatch("verify");
    };
    let verified = molten::cells::verify_ref(&store, &storage_ref, schema_ref.as_deref())?;
    debug_assert_eq!(verified.storage_ref, storage_ref, "verified ref must match requested storage_ref");
    debug_assert!(!verified.typed_ref.schema_ref.is_empty(), "verified typed ref must carry schema_ref");
    crate::app::shared::io::emit_named_receipt(receipt_out.as_ref(), "typed storage receipt", &verified.receipt_value)?;
    println!(
        "storage verify ok storage_ref={} namespace={} key={} schema_ref={} store={}",
        verified.storage_ref,
        verified.typed_ref.namespace,
        verified.typed_ref.key,
        verified.typed_ref.schema_ref,
        store.display()
    );
    Ok(())
}

fn dispatch_mismatch(command: &str) -> molten::failures::Result<()> {
    Err(molten::failures::Failure::invalid_harness(format!("storage {command} dispatch mismatch")))
}
