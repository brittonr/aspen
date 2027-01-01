/// The most sources one inventory declares.
pub const MAX_REPLAY_SOURCES: usize = 256;
/// The most observation slots, and recorded observations, one ledger carries.
pub const MAX_REPLAY_OBSERVATIONS: usize = 4_096;
/// The most opaque diagnostics one boundary attaches.
pub const MAX_REPLAY_OPAQUE_DIAGNOSTICS: usize = 8;
pub const MAX_NATIVE_PROCESS_RECORDS: u32 = 64;
pub const MAX_NATIVE_PROCESS_NON_CLAIMS: usize = 8;
pub const MAX_NATIVE_PROCESS_TEXT_BYTES: usize = 256;
/// The longest source identifier, operation identifier, or error class.
pub const MAX_REPLAY_TEXT_BYTES: usize = 128;
/// The largest recorded result one observation binds.
pub const MAX_REPLAY_OBSERVATION_BYTES: u64 = 16 * 1_048_576;
/// The most blockers one admission reports.
pub const MAX_REPLAY_BOUNDARY_BLOCKERS: usize = 64;
