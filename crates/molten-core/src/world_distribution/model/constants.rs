pub const WORLD_DISTRIBUTION_PROFILE: &str = "molten-world-distribution-v1";
pub const WORLD_DAG_DOMAIN: &str = "molten-world-commit";
pub const WORLD_DISTRIBUTION_NON_CLAIMS: &[&str] = &[
    "closure completion does not grant activation authority",
    "claim authentication does not grant local branch authority",
    "replication does not select a winning head",
    "reachability does not grant retention or deletion authority",
    "remote lease evidence does not prove peer availability",
    "local completion does not prove permanent durability or global convergence",
];

pub const MAX_WORLD_DISTRIBUTION_OBJECTS: usize = crate::content_replication::MAX_CONTENTS;
pub const MAX_WORLD_DISTRIBUTION_BYTES: u64 = crate::content_replication::MAX_REPLICATION_BYTES;
pub const MAX_WORLD_DISTRIBUTION_CLAIMS: usize = crate::dag_sync::MAX_DAG_PEERS;
pub const MAX_WORLD_DISTRIBUTION_CLAIM_BYTES: u64 = crate::world_commit::MAX_WORLD_COMMIT_CANONICAL_BYTES as u64;
pub const MAX_WORLD_RETENTION_CLASSES: usize = 16;
pub const MAX_WORLD_RETENTION_ROOTS_PER_CLASS: usize = crate::content_replication::MAX_CONTENTS;
pub const MAX_WORLD_DISTRIBUTION_DIAGNOSTICS: usize = crate::content_replication::MAX_DIAGNOSTICS;
