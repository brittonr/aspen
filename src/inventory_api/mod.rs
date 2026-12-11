//! Read-only agent (MCP) console over the catalog (`molten::inventory_api`).
//!
//! Request values, request and receipt parsing, the read-only allow-list, argument parsing, tool
//! routing, and the response and receipt of every call live in
//! `molten_catalog_upgrades_core::inventory::console`. This shell runs each route against the
//! registry, ledger and chunk store (`dispatch`) and bridges `IOValue`.

mod dispatch;

#[cfg(test)]
mod mcp_tests;

pub use molten_catalog_upgrades_core::inventory::console::READ_ONLY_TOOLS;

type IoValue = preserves::IOValue;
type Path = std::path::Path;
type Result<T, E = crate::failures::Failure> = core::result::Result<T, E>;

pub type Request = molten_catalog_upgrades_core::inventory::console::Request<IoValue>;
pub type Call = molten_catalog_upgrades_core::inventory::console::Call<IoValue>;
pub type Receipt = molten_catalog_upgrades_core::inventory::console::Receipt<IoValue>;

fn packed(value: &IoValue) -> Result<molten_preserves_core::model::PackedValue> {
    crate::codec::packed_from_iovalue(value)
}

fn io(value: molten_preserves_core::model::PackedValue) -> Result<IoValue> {
    crate::codec::iovalue_from_packed(&value)
}

pub fn mcp_request_value(tool: &str, args: Vec<IoValue>) -> Result<IoValue> {
    let args = args.iter().map(packed).collect::<Result<Vec<_>>>()?;
    io(molten_catalog_upgrades_core::inventory::console::mcp_request_value(tool, args)?)
}

pub fn call(registry_root: &Path, ledger_root: Option<&Path>, request_value: &IoValue) -> Result<Call> {
    call_with_chunk_store(registry_root, ledger_root, None, request_value)
}

// r[impl molten.catalog.mcp_readonly_tools]
// r[impl molten.catalog.no_catalog_mutation_authority]
pub fn call_with_chunk_store(
    registry_root: &Path,
    ledger_root: Option<&Path>,
    chunk_root: Option<&Path>,
    request_value: &IoValue,
) -> Result<Call> {
    let request = molten_catalog_upgrades_core::inventory::console::parse_mcp_request(&packed(request_value)?)?;
    let call = if !molten_catalog_upgrades_core::inventory::console::is_read_only(&request.tool) {
        molten_catalog_upgrades_core::inventory::console::refuse(request)?
    } else {
        match dispatch::run(registry_root, ledger_root, chunk_root, &request) {
            Ok(answer) => molten_catalog_upgrades_core::inventory::console::answer(request, &answer)?,
            Err(error) => molten_catalog_upgrades_core::inventory::console::fail(request, error.to_string())?,
        }
    };
    call.try_map_values(io)
}

pub fn parse_mcp_request(value: &IoValue) -> Result<Request> {
    let request = molten_catalog_upgrades_core::inventory::console::parse_mcp_request(&packed(value)?)?;
    request.try_map_values(io)
}

pub fn parse_mcp_receipt(value: &IoValue) -> Result<Receipt> {
    let receipt = molten_catalog_upgrades_core::inventory::console::parse_mcp_receipt(&packed(value)?)?;
    Ok(receipt.with_value(value.clone()))
}

pub fn summary(value: &IoValue) -> Result<String> {
    Ok(molten_catalog_upgrades_core::inventory::console::summary(&packed(value)?)?)
}
