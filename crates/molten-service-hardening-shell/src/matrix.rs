//! Readback of the checked-in `tests/evidence-matrix.ncl` rows, so tests can
//! require that each row's refs are exactly what its named test or producer
//! actually computes. The Nickel source keeps one field per line.

const MATRIX: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/evidence-matrix.ncl"));

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub requirement_id: String,
    pub coverage_kind: String,
    pub evidence_scope: String,
    pub target: String,
    pub command: String,
    pub artifact_refs: Vec<String>,
    pub receipt_ref: String,
}

pub fn entries() -> Vec<Entry> {
    let rows = MATRIX
        .lines()
        .filter(|line| line.trim().split_once(" = ").is_some_and(|(key, _)| key == "requirement_id"))
        .count();
    let mut entries = Vec::with_capacity(rows);
    let mut current: Option<Entry> = None;
    for line in MATRIX.lines().map(str::trim) {
        let Some((key, value)) = line.split_once(" = ") else {
            continue;
        };
        let value = value.trim_end_matches(',');
        if key == "requirement_id" {
            entries.extend(current.take());
            current = Some(Entry::default());
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        match key {
            "requirement_id" => entry.requirement_id = unquote(value),
            "coverage_kind" => entry.coverage_kind = unquote(value),
            "evidence_scope" => entry.evidence_scope = unquote(value),
            "target" => entry.target = unquote(value),
            "command" => entry.command = unquote(value),
            "artifact_refs" => {
                entry.artifact_refs = value
                    .trim_start_matches('[')
                    .trim_end_matches(']')
                    .split(',')
                    .map(str::trim)
                    .filter(|item| !item.is_empty())
                    .map(unquote)
                    .collect();
            }
            "receipt_ref" => entry.receipt_ref = unquote(value),
            _ => {}
        }
    }
    entries.extend(current);
    debug_assert_eq!(entries.len(), rows);
    debug_assert!(entries.iter().all(|entry| !entry.requirement_id.is_empty()));
    entries
}

/// The single checked-in row whose command names `command_fragment`.
pub fn entry(command_fragment: &str) -> Entry {
    let matches: Vec<_> = entries().into_iter().filter(|entry| entry.command.contains(command_fragment)).collect();
    assert_eq!(matches.len(), 1, "exactly one evidence-matrix row must name {command_fragment}");
    matches.into_iter().next().unwrap_or_default()
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').to_string()
}
