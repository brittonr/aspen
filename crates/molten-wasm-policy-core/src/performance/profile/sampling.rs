pub const FAST_PROCESSES: u32 = 1;
pub const FAST_ITERATIONS: u32 = 3;
pub const FAST_MAX_SAMPLES: u32 = 3;
pub const DEEP_PROCESSES: u32 = 10;
pub const DEEP_ITERATIONS: u32 = 10;
pub const DEEP_MAX_SAMPLES: u32 = 128;
pub const MAX_OPTIMIZATION_CONCURRENCY: u32 = 16;
pub const MAX_OPTIMIZATION_QUEUE_DEPTH: u32 = 64;
pub const MAX_POOL_MEMORIES: u32 = 32;
pub const MAX_POOL_TABLES: u32 = 32;
pub const REVIEWED_OPTIMIZATION_PROFILE_IDS: &[&str] = &[
    "molten.wasm.optimization.baseline.v1",
    "molten.wasm.optimization.pooling.v1",
    "molten.wasm.optimization.cow.v1",
    "molten.wasm.optimization.instance-pre.v1",
];
