use std::io::Read;
use std::io::Write;

pub(super) fn read_preserves_file(path: &std::path::Path) -> molten::error::Result<preserves::IOValue> {
    let mut file = molten::materialization::open_explicit_input_file(path)?;
    let mut text = String::new();
    file.read_to_string(&mut text).map_err(molten::error::Failure::from)?;
    molten::preserves_rail::parse_text(&text)
}

/// Bounded raw read of a caller-selected receipt file; decoding is the operator core's job.
pub(super) fn read_receipt_bytes(path: &std::path::Path) -> molten::error::Result<Vec<u8>> {
    let file = molten::materialization::open_explicit_input_file(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_RECEIPT_BYTES + 1).read_to_end(&mut bytes).map_err(molten::error::Failure::from)?;
    if bytes.len() as u64 > MAX_RECEIPT_BYTES {
        return Err(molten::error::Failure::invalid_harness(format!(
            "receipt {} exceeds {MAX_RECEIPT_BYTES} bytes",
            path.display()
        )));
    }
    Ok(bytes)
}

const MAX_RECEIPT_BYTES: u64 = 64 * 1024 * 1024;
const MAX_SPEC_INVENTORY_ENTRIES: usize = 100_000;

/// `spec.md` paths, relative to `root`, that a strict Cairn validation of `root` must cover:
/// accepted specs under `.cairn/specs` and change deltas under `.cairn/changes/<change>/specs`.
pub(super) fn cairn_spec_inventory(root: &std::path::Path) -> molten::error::Result<Vec<String>> {
    let mut pending = vec![std::path::PathBuf::from(".cairn/specs")];
    let changes = root.join(".cairn/changes");
    if changes.is_dir() {
        for entry in std::fs::read_dir(&changes).map_err(molten::error::Failure::from)? {
            let entry = entry.map_err(molten::error::Failure::from)?;
            pending.push(std::path::Path::new(".cairn/changes").join(entry.file_name()).join("specs"));
        }
    }
    let mut paths = Vec::new();
    let mut visited = 0_usize;
    while let Some(relative) = pending.pop() {
        visited += 1;
        if visited > MAX_SPEC_INVENTORY_ENTRIES {
            return Err(molten::error::Failure::invalid_harness("Cairn spec inventory exceeds its entry bound"));
        }
        let absolute = root.join(&relative);
        if absolute.is_dir() {
            for entry in std::fs::read_dir(&absolute).map_err(molten::error::Failure::from)? {
                let entry = entry.map_err(molten::error::Failure::from)?;
                pending.push(relative.join(entry.file_name()));
            }
        } else if relative.file_name() == Some(std::ffi::OsStr::new("spec.md")) {
            let text = relative.to_str().ok_or_else(|| {
                molten::error::Failure::invalid_harness(format!("Cairn spec path {} is not UTF-8", relative.display()))
            })?;
            if paths.len() >= MAX_SPEC_INVENTORY_ENTRIES {
                return Err(molten::error::Failure::invalid_harness("Cairn spec inventory exceeds its entry bound"));
            }
            paths.extend([text.to_string()]);
        }
    }
    paths.sort();
    Ok(paths)
}

pub(super) fn write_file(path: &std::path::Path, contents: &str) -> molten::error::Result<()> {
    let mut file = molten::materialization::create_explicit_output_file(path)?;
    file.write_all(contents.as_bytes()).map_err(molten::error::Failure::from)?;
    file.flush().map_err(molten::error::Failure::from)
}
