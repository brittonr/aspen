//! Canonical `#![no_std]` Kamacite `vein`-generated fleet domain types re-exported for
//! `molten-evidence-proof-core` consumers.
// r[impl molten.kamacite.vein_generated_nostd_domain_types]

mod part1 {
    pub use kamacite_core::fleet_domain_types::B3Digest;
    pub use kamacite_core::fleet_domain_types::Blake3Hex;
    pub use kamacite_core::fleet_domain_types::DomainTypeError;
    pub use kamacite_core::fleet_domain_types::FlakeReplayRecord;
    pub use kamacite_core::fleet_domain_types::FleetTcbPins;
    pub use kamacite_core::fleet_domain_types::MantleGcLease;
    pub use kamacite_core::fleet_domain_types::MantleRemoteBuilders;
    pub use kamacite_core::fleet_domain_types::MantleSealPolicy;
}

mod part2 {
    pub use kamacite_core::fleet_domain_types::QuorumAuthPolicy;
    pub use kamacite_core::fleet_domain_types::QuorumThreshold;
    pub use kamacite_core::fleet_domain_types::RescueGuardPolicy;
    pub use kamacite_core::fleet_domain_types::RisingTidePolicy;
    pub use kamacite_core::fleet_domain_types::RisingTideProvenanceClass;
    pub use kamacite_core::fleet_domain_types::SCHEMA_BLAKE3;
    pub use kamacite_core::fleet_domain_types::SourceGateTrust;
    pub use kamacite_core::fleet_domain_types::SymlinkClass;
}

pub use self::part1::*;
pub use self::part2::*;
