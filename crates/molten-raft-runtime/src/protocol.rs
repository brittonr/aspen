//! Authenticated wire codec for `molten-raft-core` envelopes plus content-addressed
//! command and snapshot payloads.
//!
//! Every frame carries a 32-byte BLAKE3 keyed MAC derived from the shared
//! [`ClusterKey`], and all attached command/snapshot payloads are verified against
//! their BLAKE3 content references before reaching the Raft driver.

mod codec;
mod credential;
mod inbound;
mod outbound;
mod types;

pub use codec::decode_frame;
pub use codec::encode_frame;
pub use credential::ClusterKey;
pub use credential::GenesisSeedPayload;
pub use credential::MAX_FRAME_BYTES;
pub use credential::MAX_SNAPSHOT_BYTES;
pub use credential::MIN_SECRET_BYTES;
pub use credential::RuntimeFrame;
