fn sample_rising_tide_receipt(hex: &str) -> molten::rising_tide::RisingTideReceipt {
    molten::rising_tide::RisingTideReceipt {
        schema: String::from(molten::rising_tide::RISING_TIDE_RECEIPT_SCHEMA),
        repo: String::from("Aspen"),
        git_rev: String::from("0000000000000000000000000000000000000000"),
        host: String::from("test"),
        arch: String::from("x86_64-linux"),
        generation_blake3: String::from(hex),
        provenance_class: molten::rising_tide::RisingTideProvenanceClass::LoopbackUnit,
        status: molten::rising_tide::RisingTideStatus::Verified,
        profile: Some(String::from("p")),
        replay_digest_blake3: Some(String::from(hex)),
        guest_image_closure_digest: Some(String::from(hex)),
        non_claims: vec![String::from("nc")],
        recorded_at_unix_secs: 1,
        fabric_logical_tick: 1,
        ttl_secs: 60,
        signer_key_id: String::from(hex),
        signature_hex: String::from(hex),
    }
}

struct SchemaSelector<'a> {
    surface: &'a str,
    schema_key: &'a str,
}

fn contract_required_fields(doc: &serde_json::Value, selector: SchemaSelector<'_>) -> Result<Vec<String>, String> {
    let entries =
        doc["payload"]["surfaces"][selector.surface]["envelope_schemas"][selector.schema_key]["required_fields"]
            .as_array()
            .ok_or("contract schema required_fields")?;
    entries
        .iter()
        .map(|value| value.as_str().map(String::from).ok_or_else(|| String::from("field str")))
        .collect()
}

fn assert_renamed_mantle_trust_fails_closed(
    mut checked_in: serde_json::Value,
    contract_trust_keys: &[String],
    hex: &str,
) -> Result<(), String> {
    #[derive(serde::Serialize)]
    struct MutatedPayload<'a> {
        schema: &'static str,
        host: &'static str,
        molten_bin_path: &'static str,
        molten_bin_blake3: &'a str,
        fleet_tcb_ca_dir: &'static str,
        fleet_tcb_pins_blake3: &'a str,
        ed25519_public_key: &'a str,
        signature_hex_v2: &'a str,
    }
    let mutated_keys = molten_cli::manifest::derive_serialized_object_keys(&MutatedPayload {
        schema: molten::daemon_core::MANTLE_TRUST_SCHEMA,
        host: "test",
        molten_bin_path: "/run/current-system/sw/bin/molten",
        molten_bin_blake3: hex,
        fleet_tcb_ca_dir: "/etc/onixos/fleet-tcb-ca-path",
        fleet_tcb_pins_blake3: hex,
        ed25519_public_key: hex,
        signature_hex_v2: hex,
    })
    .map_err(|err| format!("derive mutated keys: {err}"))?;
    assert_ne!(
        mutated_keys.as_slice(),
        contract_trust_keys,
        "renamed struct field must diverge from locked contract"
    );

    checked_in["payload"]["surfaces"]["source-gate-trust"]["envelope_schemas"]["mantle_trust"]["required_fields"] =
        serde_json::json!(mutated_keys);
    let encoded = serde_json::to_vec_pretty(&checked_in).map_err(|err| format!("encode json: {err}"))?;
    let Err(err) = molten_cli::manifest::check_contract_bytes(&encoded) else {
        return Err(String::from("renamed envelope struct field must fail contract check closed"));
    };
    assert!(
        err.to_string().contains("source-gate-trust.envelope_schemas.mantle_trust"),
        "expected envelope schema diff diagnostic, got: {err}"
    );
    Ok(())
}

// r[verify molten.contracts.locked_cli_and_json_export]
#[test]
fn envelope_required_fields_track_live_serialized_structs_and_catch_field_renames() {
    let checked_in: serde_json::Value = serde_json::from_slice(
        &std::fs::read(crate::locked_contract_path().expect("checked-in contract path"))
            .expect("read checked-in contract"),
    )
    .expect("parse checked-in contract");

    let hex = "0000000000000000000000000000000000000000000000000000000000000000";
    let live_receipt_keys = molten_cli::manifest::derive_serialized_object_keys(&sample_rising_tide_receipt(hex))
        .expect("derive live keys");
    let contract_receipt_keys = contract_required_fields(&checked_in, SchemaSelector {
        surface: "rising-tide",
        schema_key: "receipt",
    })
    .expect("receipt keys");
    assert_eq!(contract_receipt_keys, live_receipt_keys);

    let real_trust = molten::daemon_core::MantleTrust {
        schema: String::from(molten::daemon_core::MANTLE_TRUST_SCHEMA),
        host: String::from("test"),
        molten_bin_path: String::from("/run/current-system/sw/bin/molten"),
        molten_bin_blake3: String::from(hex),
        fleet_tcb_ca_dir: String::from("/etc/onixos/fleet-tcb-ca-path"),
        fleet_tcb_pins_blake3: String::from(hex),
        ed25519_public_key: String::from(hex),
        signature_hex: String::from(hex),
    };
    let live_trust_keys = molten_cli::manifest::derive_serialized_object_keys(&real_trust).expect("derive trust keys");
    let contract_trust_keys = contract_required_fields(&checked_in, SchemaSelector {
        surface: "source-gate-trust",
        schema_key: "mantle_trust",
    })
    .expect("trust keys");
    assert_eq!(contract_trust_keys, live_trust_keys);

    assert_renamed_mantle_trust_fails_closed(checked_in, &contract_trust_keys, hex)
        .expect("renamed mantle trust fails closed");
}
