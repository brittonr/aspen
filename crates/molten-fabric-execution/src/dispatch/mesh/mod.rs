//! Location-transparent `actor://<namespace>/<key>` cluster routing, Raft-committed
//! placement admission, dormant snapshot wake, retry deduplication, and incarnation-fenced
//! failover for [`super::ClusterActorRouter`].
//!
//! r[impl molten.addressable_actor.location_transparent_cluster_mesh]
//! r[impl molten.fabric_membership.live_liveness_and_epoch_placement]

pub(super) mod failover;
pub(super) mod invoke;
pub(super) mod placement;
pub(super) mod types;

pub use types::ClusterForwardTransport;
pub use types::ClusterInvocationReceipt;
pub use types::ClusterInvocationRequest;
pub use types::DormantWakeReceipt;
pub use types::FencedWriteAttempt;
pub use types::ForwardedActorFrame;
pub use types::RaftFailoverReceipt;
pub use types::RaftFailoverRequest;
pub use types::RecordingForwardTransport;
pub use types::UncertainEffectInput;
pub use types::UncertainEffectRecord;
