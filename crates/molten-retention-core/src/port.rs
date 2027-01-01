//! The read port over stored retention artifacts (the shell's `Shelf` implements it).
//!
//! Kernel steps that consult earlier artifacts (admissions, remote clearances, pins, tombstones,
//! plans, applies, execution gates, audits, and receipts) read them through [`Store`]. The kernel
//! validates every reference, decodes and checks every value it reads, and returns the artifacts
//! it decided on; the `molten` shell owns the on-disk layout, every write, and the write order.

/// One directory of the artifact store; the kernel owns the directory names.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum Directory {
    Pins,
    Admissions,
    RemoteClearances,
    RemoteClearanceRequests,
    RemoteClearanceResponses,
    RemoteClearanceImports,
    RemoteClearanceLiveWorkflows,
    GcPlans,
    GcApplies,
    GcExecutes,
    GcAudits,
    Receipts,
    Tombstones,
}

impl Directory {
    /// Every directory, in the order a shell creates them.
    pub const ALL: [Self; 13] = [
        Self::Pins,
        Self::Admissions,
        Self::RemoteClearances,
        Self::RemoteClearanceRequests,
        Self::RemoteClearanceResponses,
        Self::RemoteClearanceImports,
        Self::RemoteClearanceLiveWorkflows,
        Self::GcPlans,
        Self::GcApplies,
        Self::GcExecutes,
        Self::GcAudits,
        Self::Receipts,
        Self::Tombstones,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pins => "pins",
            Self::Admissions => "admissions",
            Self::RemoteClearances => "remote-clearances",
            Self::RemoteClearanceRequests => "remote-clearance-requests",
            Self::RemoteClearanceResponses => "remote-clearance-responses",
            Self::RemoteClearanceImports => "remote-clearance-imports",
            Self::RemoteClearanceLiveWorkflows => "remote-clearance-live-workflows",
            Self::GcPlans => "gc-plans",
            Self::GcApplies => "gc-applies",
            Self::GcExecutes => "gc-executes",
            Self::GcAudits => "gc-audits",
            Self::Receipts => "receipts",
            Self::Tombstones => "tombstones",
        }
    }
}

/// Read access to stored artifacts.
///
/// `read_value` returns the value stored under a canonical reference the kernel has already
/// validated. `list_entries` lists the stored artifacts of one directory (none when it does not
/// exist) and `read_entry` reads one of them; the kernel decodes and filters each.
pub trait Store {
    /// The adapter failure; its rendering is embedded in `*-unreadable:` diagnostics.
    type Error: core::fmt::Display;
    /// One listed artifact.
    type Entry;

    fn read_value(
        &self,
        directory: Directory,
        reference: &str,
    ) -> Result<molten_preserves_core::model::PackedValue, Self::Error>;

    fn list_entries(&self, directory: Directory) -> Result<Vec<Self::Entry>, Self::Error>;

    fn read_entry(&self, entry: &Self::Entry) -> Result<molten_preserves_core::model::PackedValue, Self::Error>;
}

/// The value stored under `reference`, with a store failure kept as
/// [`crate::failure::PortError::Store`].
pub fn fetch<S: Store + ?Sized>(
    store: &S,
    directory: Directory,
    reference: &str,
) -> crate::failure::Result<molten_preserves_core::model::PackedValue, crate::failure::PortError<S::Error>> {
    store.read_value(directory, reference).map_err(crate::failure::PortError::Store)
}

/// Visits every stored artifact of `directory` in listing order; the first read failure or
/// `visit` denial stops the scan.
pub fn scan<S, Visit>(
    store: &S,
    directory: Directory,
    mut visit: Visit,
) -> crate::failure::Result<(), crate::failure::PortError<S::Error>>
where
    S: Store + ?Sized,
    Visit: FnMut(&molten_preserves_core::model::PackedValue) -> crate::failure::Result<()>,
{
    let entries = store.list_entries(directory).map_err(crate::failure::PortError::Store)?;
    for entry in &entries {
        let value = store.read_entry(entry).map_err(crate::failure::PortError::Store)?;
        visit(&value)?;
    }
    Ok(())
}
