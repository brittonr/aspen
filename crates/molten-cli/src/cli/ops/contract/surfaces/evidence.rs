fn insert_rising_tide_receipt_schema(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let receipt = molten::rising_tide::RisingTideReceipt {
        schema: String::from(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: String::from("Aspen"),
        git_rev: String::from("0000000000000000000000000000000000000000"),
        host: String::from("contract-sample"),
        arch: String::from("x86_64-linux"),
        generation_blake3: String::from(super::SAMPLE_HEX),
        provenance_class: molten::rising_tide::RisingTideProvenanceClass::LoopbackUnit,
        status: molten::rising_tide::RisingTideStatus::Verified,
        profile: Some(String::from("sample")),
        replay_digest_blake3: Some(String::from(super::SAMPLE_HEX)),
        guest_image_closure_digest: Some(String::from(super::SAMPLE_HEX)),
        non_claims: vec![String::from("sample")],
        recorded_at_unix_secs: 0,
        fabric_logical_tick: 0,
        ttl_secs: 60,
        signer_key_id: String::from(super::SAMPLE_HEX),
        signature_hex: String::from(super::SAMPLE_HEX),
    };
    schemas.insert(
        String::from("receipt"),
        super::kamacite_v2_env_schema(
            molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA,
            &receipt,
            super::Boundary("signed-provenance-receipt"),
        )?,
    );
    debug_assert!(schemas.contains_key("receipt"));
    debug_assert!(!receipt.schema.is_empty());
    Ok(())
}

fn insert_rising_tide_schedule_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let schedule = molten::rising_tide::RisingTideSchedule {
        schema: String::from(molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA),
        schedule_id: String::from("sample"),
        profile: String::from("sample"),
        required_verify_kvm: false,
        required_arch: Some(String::from("x86_64-linux")),
        interval_secs: 60,
        generation_fence: 1,
        next_due_unix_secs: 60,
        last_claimed_by: Some(String::from("sample")),
        last_receipt_blake3: Some(String::from(super::SAMPLE_HEX)),
    };
    let durable = molten::rising_tide::DurableScheduleV1 {
        schema: String::from(molten::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA),
        schedule_id: String::from("sample"),
        target_job: String::from("sample"),
        every_ticks: 60,
        next_due_tick: 60,
        lease_ttl_ticks: 30,
        catch_up: molten::rising_tide::RisingTideCatchUpPolicy::RunLatestOnce,
        fence_term: 1,
        fence_index: 1,
        holder_node: Some(String::from("sample")),
        last_receipt_ref: Some(String::from(super::SAMPLE_REF)),
        required_capabilities: std::collections::BTreeSet::new(),
    };
    schemas.insert(
        String::from("schedule"),
        super::json_env_schema(
            molten::rising_tide::RISING_TIDE_SCHEDULE_SCHEMA,
            &schedule,
            super::Boundary("generation-fenced-schedule"),
        )?,
    );
    schemas.insert(
        String::from("durable_schedule"),
        super::json_env_schema(
            molten::rising_tide::RISING_TIDE_DURABLE_SCHEDULE_SCHEMA,
            &durable,
            super::Boundary("generation-fenced-schedule"),
        )?,
    );
    debug_assert!(schemas.contains_key("schedule"));
    debug_assert!(schemas.contains_key("durable_schedule"));
    Ok(())
}

fn insert_rising_tide_eval_schemas(
    schemas: &mut std::collections::BTreeMap<String, super::super::model::EnvelopeSchemaSpec>,
) -> molten::failures::Result<()> {
    let matrix = molten::rising_tide::FleetCapabilityMatrix {
        schema: String::from(molten::rising_tide::RISING_TIDE_MATRIX_SCHEMA),
        evaluated_at_unix_secs: 0,
        columns: Vec::new(),
        rows: Vec::new(),
        rejected_receipts: Vec::new(),
        unmapped_receipt_blake3s: Vec::new(),
    };
    let verdict = molten::rising_tide::RisingTidePromotionVerdict {
        schema: String::from(molten::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA),
        allowed: false,
        decision: molten::rising_tide::PromotionDecision::Deny,
        candidate_generation_blake3: String::from(super::SAMPLE_HEX),
        evaluated_at_unix_secs: 0,
        required_classes: Vec::new(),
        satisfied_classes: std::collections::BTreeMap::new(),
        missing_classes: Vec::new(),
        uncovered_repos: Vec::new(),
        rejected_receipts: Vec::new(),
        reasons: Vec::new(),
        break_glass_used: false,
        break_glass_approver_kind: Some(String::from("yubikey-piv")),
        break_glass_non_claims: Vec::new(),
    };
    let break_glass = molten::rising_tide::HardwareBreakGlass {
        schema: String::from(molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA),
        candidate_generation_blake3: String::from(super::SAMPLE_HEX),
        approver_kind: String::from("yubikey-piv"),
        reason: String::from("sample"),
        non_claims: vec![String::from("sample")],
        issued_at_unix_secs: 0,
        expires_at_unix_secs: 60,
        signer_key_id: String::from(super::SAMPLE_HEX),
        signature_hex: String::from(super::SAMPLE_HEX),
    };
    schemas.insert(
        String::from("matrix"),
        super::json_env_schema(
            molten::rising_tide::RISING_TIDE_MATRIX_SCHEMA,
            &matrix,
            super::Boundary("read-only-capability-projection"),
        )?,
    );
    schemas.insert(
        String::from("promotion_verdict"),
        super::json_env_schema(
            molten::rising_tide::RISING_TIDE_PROMOTION_VERDICT_SCHEMA,
            &verdict,
            super::Boundary("fail-closed-promotion-gate"),
        )?,
    );
    schemas.insert(
        String::from("break_glass"),
        super::json_env_schema(
            molten::rising_tide::RISING_TIDE_BREAK_GLASS_SCHEMA,
            &break_glass,
            super::Boundary("hardware-attested-break-glass"),
        )?,
    );
    debug_assert!(schemas.contains_key("matrix"));
    debug_assert!(schemas.contains_key("promotion_verdict"));
    Ok(())
}

pub(super) fn build_rising_tide_surface() -> molten::failures::Result<super::super::model::SurfaceContract> {
    let mut schemas = std::collections::BTreeMap::new();
    insert_rising_tide_receipt_schema(&mut schemas)?;
    insert_rising_tide_schedule_schemas(&mut schemas)?;
    insert_rising_tide_eval_schemas(&mut schemas)?;
    debug_assert_eq!(schemas.len(), 6);
    debug_assert!(schemas.contains_key("receipt"));
    Ok(super::super::model::SurfaceContract {
        cli_roots: vec![String::from("molten rising-tide")],
        subcommands: vec![
            String::from("emit"),
            String::from("matrix"),
            String::from("promote-check"),
            String::from("schedule-due"),
            String::from("schedule-set"),
        ],
        envelope_encoding: String::from(super::super::model::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        non_claims: vec![String::from(
            "rising-tide receipts persist as canonical kamacite-preserves-packed-canonical-v2 vein_envelope \
             records (.preserves); schedules, matrix/verdict stdout projections, and hardware break-glass records \
             remain legacy-json-v1",
        )],
        envelope_schemas: schemas,
    })
}
