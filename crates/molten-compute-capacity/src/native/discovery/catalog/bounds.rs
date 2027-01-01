/// Canonical schema identifier for Kiln-compatible `molten.compute.offer.v1` fleet GRES offers.
pub const FLEET_COMPUTE_OFFER_V1_SCHEMA: &str = "molten.compute.offer.v1";
/// Maximum serialized byte size matching Kiln's `MAX_PRESSURE_PROBE_BYTES` /
/// `MAX_COMPUTE_OBSERVATION_BYTES` (64 KiB).
pub const MAX_FLEET_OFFER_BYTES: usize = 65_536;
/// Maximum accelerators accepted in one host offer.
pub const MAX_FLEET_ACCELERATORS: usize = 32;
/// Maximum warm Bao CAS model-weight digests accepted in one host offer.
pub const MAX_FLEET_WARM_MODEL_DIGESTS: usize = 128;
/// Maximum KV-cache prefix affinity keys accepted in one host offer.
pub const MAX_FLEET_KV_CACHE_PREFIXES: usize = 128;
/// Maximum peer interconnect links accepted in one host offer.
pub const MAX_FLEET_PEER_LINKS: usize = 32;
/// Maximum byte length for device IDs, labels, host IDs, and KV-cache prefix keys.
pub const MAX_FLEET_TOKEN_BYTES: usize = 128;
/// Maximum exact integer VRAM bound (`2^53 - 1`, matching Kiln `MAX_EXACT_VRAM_MIB`).
pub const MAX_FLEET_VRAM_MIB: u64 = 9_007_199_254_740_991;
/// Maximum utilization permille (`100.0%`).
pub const MAX_FLEET_UTIL_PERMILLE: u16 = 1_000;
/// Minimum valid interconnect MTU (bytes).
pub const MIN_FLEET_MTU_BYTES: u32 = 576;
/// Maximum valid interconnect MTU (bytes).
pub const MAX_FLEET_MTU_BYTES: u32 = 65_535;
/// Maximum valid interconnect bandwidth (Gbps).
pub const MAX_FLEET_BANDWIDTH_GBPS: u32 = 10_000;
