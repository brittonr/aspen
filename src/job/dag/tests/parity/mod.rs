//! Parity pins against the pre-extraction root job DAG (`6c0716b44`, root test
//! `job_dag_parity_capture`, kept with its output and regeneration command in
//! `.cairn/archive/2026-11-29-extract-no-std-retention-evidence-job-and-catalog-kernels/evidence/
//! job-dag-parity-capture/`) for the rows the kernel's parity tests cannot rebuild:
//! selected-sequence values and analysis (their stage signatures hash the shell registry's source
//! text), local runs and their memo keys and tool ref (stage execution and the eval cache), the
//! sync, admission, execution and worker loopbacks (registry, provenance, authority and Octet-gate
//! state), and the remote-dataspace envelope a worker request is delivered in.
//!
//! Every group rebuilds the capture's fixed inputs with the shell's public builders and must yield
//! exactly the captured rows with its prefixes: a changed, missing or extra row fails. The eleven
//! loopback rows downstream of an Octet-gated admission also hash the root manifest, so their
//! groups pin the base commit's manifest bytes (see `loopbacks`).
// r[verify molten.job_dag.no_std_job_dag_kernel]

use super::*;

mod delivery;
mod graphs;
mod loopbacks;
/// The base capture's `(row, value)` pins, split by row family.
mod pins {
    pub(super) mod graph;
    pub(super) mod state;
}
mod runs;
mod selected;

use self::graphs::*;

type Rows = std::collections::BTreeMap<String, String>;

/// The row prefixes each group pins.
const GROUPS: &[&[&str]] = &[
    selected::VALUE_ROWS,
    selected::ANALYSIS_ROWS,
    runs::RUN_ROWS,
    runs::KEY_ROWS,
    loopbacks::COPY_ROWS,
    loopbacks::COPY_GATED_ROWS,
    loopbacks::WORKER_ROWS,
    loopbacks::WORKER_GATED_ROWS,
    delivery::ENVELOPE_ROWS,
];

/// One captured row.
fn row(name: &str, value: impl Into<String>) -> (String, String) {
    (name.to_string(), value.into())
}

/// A list row: `[a,b,...]`.
fn listing(values: &[String]) -> String {
    format!("[{}]", values.join(","))
}

/// `canonical_hash(value)`: the capture's `h(value)`.
fn hashed(value: &IoValue) -> String {
    crate::preserves_rail::canonical_hash(value).expect("parity hash")
}

fn is_pinned_by(name: &str, prefixes: &[&str]) -> bool {
    prefixes.iter().any(|prefix| name.starts_with(prefix))
}

/// Every captured `(row, value)` pin.
fn captured() -> impl Iterator<Item = &'static (&'static str, &'static str)> {
    pins::graph::CAPTURED.iter().chain(pins::state::CAPTURED)
}

/// Assert that `actual` is exactly the pinned rows whose names start with one of `prefixes`.
fn pin_group(prefixes: &[&str], actual: impl IntoIterator<Item = (String, String)>) {
    let expected = captured()
        .filter(|(name, _)| is_pinned_by(name, prefixes))
        .map(|(name, value)| row(name, *value))
        .collect::<Rows>();
    assert_eq!(actual.into_iter().collect::<Rows>(), expected, "parity rows {prefixes:?}");
}

#[test]
fn every_shell_only_row_is_pinned_by_exactly_one_group() {
    let misgrouped = captured()
        .filter(|(name, _)| GROUPS.iter().filter(|prefixes| is_pinned_by(name, prefixes)).count() != 1)
        .map(|(name, _)| *name)
        .collect::<Vec<_>>();
    assert_eq!(misgrouped, Vec::<&str>::new());
    assert_eq!(captured().count(), 91);
}
