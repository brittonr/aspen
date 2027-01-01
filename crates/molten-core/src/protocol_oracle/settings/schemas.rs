/// The schema of every runtime projection.
pub const PROJECTION_SCHEMA: &str = "molten.protocol-projection.v1";
/// The schema of the typed oracle profile.
pub const ORACLE_PROFILE_SCHEMA: &str = "molten.protocol-oracle-profile.v1";
/// The BLAKE3 derive-key context of projection refs.
pub const PROJECTION_DOMAIN: &str = "molten.protocol-projection.v1";
/// The BLAKE3 derive-key context of projected state refs.
pub const STATE_DOMAIN: &str = "molten.protocol-state.v1";
/// The BLAKE3 derive-key context of novelty identities.
pub const NOVELTY_DOMAIN: &str = "molten.protocol-novelty.v1";
/// The BLAKE3 derive-key context of evidence refs.
pub const EVIDENCE_DOMAIN: &str = "molten.protocol-oracle-evidence.v1";
/// The record label of every projection.
pub const PROJECTION_LABEL: &str = "protocol-projection";

/// The non-claims every protocol oracle profile and evidence bundle carries.
pub const PROTOCOL_ORACLE_NON_CLAIMS: &[&str] = &[
    "simulation results do not prove KVM, live, production, or release behavior",
    "oracle results hold only for the recorded world, scheduler, workload, faults, and projections",
    "work counters are deterministic algorithmic observations, not hardware performance",
    "an independent oracle can share a defect with the implementation it checks",
];
