//! Operational surface envelope schemas derived live from real Rust structs and Preserves
//! records for `rising-tide`, `mantle-coord`, `source-gate-trust`, `fabric-time`, and
//! `node-runtime-ops`.
// r[impl molten.contracts.locked_cli_and_json_export]

#[path = "surfaces/attest.rs"]
mod attest;
#[path = "surfaces/evidence.rs"]
mod evidence;
#[path = "surfaces/nodeops.rs"]
mod nodeops;

const SAMPLE_HEX: &str = "0000000000000000000000000000000000000000000000000000000000000000";
const SAMPLE_REF: &str = "blake3:0000000000000000000000000000000000000000000000000000000000000000";

pub(super) fn build_surface_contracts()
-> molten::failures::Result<std::collections::BTreeMap<String, super::model::SurfaceContract>> {
    let mut surfaces = std::collections::BTreeMap::new();
    surfaces.insert(String::from("rising-tide"), evidence::build_rising_tide_surface()?);
    surfaces.insert(String::from("mantle-coord"), attest::build_mantle_coord_surface()?);
    surfaces.insert(String::from("source-gate-trust"), attest::build_source_gate_trust_surface()?);
    surfaces.insert(String::from("fabric-time"), attest::build_fabric_time_surface()?);
    surfaces.insert(String::from("node-runtime-ops"), nodeops::build_node_runtime_surface()?);
    Ok(surfaces)
}

struct Boundary<'a>(&'a str);

fn json_env_schema<T: serde::Serialize>(
    schema_id: &str,
    sample: &T,
    trust_boundary: Boundary<'_>,
) -> molten::failures::Result<super::model::EnvelopeSchemaSpec> {
    Ok(super::model::EnvelopeSchemaSpec {
        schema_id: String::from(schema_id),
        format: String::from(super::model::CURRENT_JSON_ENVELOPE_ENCODING),
        required_fields: super::model::derive_serialized_object_keys(sample)?,
        trust_boundary: String::from(trust_boundary.0),
    })
}

fn kamacite_v2_env_schema<T: serde::Serialize>(
    schema_id: &str,
    sample: &T,
    trust_boundary: Boundary<'_>,
) -> molten::failures::Result<super::model::EnvelopeSchemaSpec> {
    Ok(super::model::EnvelopeSchemaSpec {
        schema_id: String::from(schema_id),
        format: String::from(super::model::KAMACITE_PRESERVES_V2_ENVELOPE_ENCODING),
        required_fields: super::model::derive_serialized_object_keys(sample)?,
        trust_boundary: String::from(trust_boundary.0),
    })
}

fn extract_preserves_field_name(entry: &preserves::Value<preserves::IOValue>) -> Option<String> {
    if !(entry.is_record() && entry.label().as_symbol().as_deref() == Some("field") && entry.len() >= 1) {
        return None;
    }
    let name = entry.index(0);
    if let Some(symbol) = name.as_symbol() {
        Some(symbol.as_ref().to_owned())
    } else {
        name.as_string().map(|text| text.as_ref().to_owned())
    }
}

fn preserves_record_schema(
    value: &preserves::IOValue,
    trust_boundary: &str,
) -> molten::failures::Result<super::model::EnvelopeSchemaSpec> {
    if !value.is_record() {
        return Err(molten::failures::Failure::invalid_harness(
            "fabric-time contract sample must be a Preserves record",
        ));
    }
    let schema_id = value.label().as_symbol().map(|symbol| symbol.as_ref().to_owned()).ok_or_else(|| {
        molten::failures::Failure::invalid_harness("fabric-time Preserves record label must be a symbol")
    })?;
    let mut fields = std::collections::BTreeSet::new();
    for entry in value.iter() {
        if let Some(field_name) = extract_preserves_field_name(&entry) {
            fields.insert(field_name);
        }
    }
    debug_assert!(!schema_id.is_empty());
    debug_assert!(!trust_boundary.is_empty());
    Ok(super::model::EnvelopeSchemaSpec {
        schema_id,
        format: String::from(super::model::CURRENT_PRESERVES_TEXT_ENCODING),
        required_fields: fields.into_iter().collect(),
        trust_boundary: String::from(trust_boundary),
    })
}
