/// Canonical schema ref covering the four Continuity & Workspace assertion record families.
pub const CONTINUITY_ASSERTION_SCHEMA_REF: &str = "onix.mesh.aspen.assertion.v1";

pub const MAX_CONTINUITY_ASSERTION_BYTES: u64 = 65_536;
pub const MAX_CONTINUITY_ASSERTION_DEPTH: u64 = 16;
pub const MAX_CONTINUITY_ASSERTION_NODES: u64 = 2_048;
pub const MAX_CONTINUITY_ASSERTION_ITEMS: u64 = 256;
pub const MAX_CONTINUITY_NAMESPACES: usize = 64;
pub const MAX_CONTINUITY_AUTHORITY_NODES: usize = 32;
pub const MAX_CONTINUITY_GRANTS: usize = 512;
pub const MAX_CONTINUITY_SESSION_FENCES: usize = 1_024;
pub const MAX_CONTINUITY_REVOKED_CAPABILITIES: usize = 4_096;
pub const MAX_CONTINUITY_LEASE_TTL_TICKS: u64 = 86_400;
pub const MAX_CONTINUITY_GRANT_TTL_TICKS: u64 = MAX_CONTINUITY_LEASE_TTL_TICKS;
