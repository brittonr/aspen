//! State-root file names, control limits, and their compile-time bounds.

pub(in super::super) const CONFIG_FILE: &str = "config.preserves";

pub(in super::super) const PROFILE_RESOLUTION_FILE: &str = "profile-resolution.preserves";

pub(in super::super) const STARTUP_FILE: &str = "startup-receipt.preserves";

pub(in super::super) const HEALTH_FILE: &str = "health-receipt.preserves";

pub(in super::super) const SHUTDOWN_FILE: &str = "shutdown-receipt.preserves";

/// The latest denied unclean-run classification; a denial changes nothing else in the root.
pub(in super::super) const UNCLEAN_RUN_DENIAL_FILE: &str = "unclean-run-classification-denial.preserves";

pub(in super::super) const NODE_UNCLEAN_RUN_CLASSIFICATION_SCHEMA: &str = "molten.node.unclean-run-classification.v1";

/// Versioned schema for continuous event-driven daemon `--unclean-restart classify-v2` receipts.
pub(in super::super) const NODE_UNCLEAN_RUN_CLASSIFICATION_SCHEMA_V2: &str =
    "molten.node.unclean-run-classification.v2";

/// Canonical Preserves schema for durable continuous-daemon WAL intent records.
pub(in super::super) const NODE_WAL_INTENT_SCHEMA_V1: &str = "molten.node.wal-intent.v1";

/// Capability-rooted subdirectory under `control/service` holding checksummed WAL intent frames.
pub(in super::super) const CONTROL_SERVICE_WAL_INTENTS_DIR: &str = "control/service/wal-intents";

/// Capability-rooted optional Redb WAL store verified fail-closed during `classify-v2`.
pub(in super::super) const CONTROL_SERVICE_WAL_REDB_FILE: &str = "control/service/wal.redb";

/// Maximum WAL intent records reconciled in one `classify-v2` recovery pass.
pub(in super::super) const MAX_WAL_INTENT_RECORDS: usize = 4096;

/// Steady-state idle write budget (0.5 KiB/s) enforced for continuous event-driven daemon mode.
pub const CONTINUOUS_DAEMON_IDLE_WRITE_BUDGET_BYTES_PER_SEC: u64 = 512;

/// Present when the root selects native service hosting, whose hosted services act outside the
/// root.
pub(in super::super) const NATIVE_HOSTING_SELECTOR: &str = "service-host-startup";

pub(in super::super) const CONTROL_STATUS_FILE: &str = "status-control-receipt.preserves";

pub(in super::super) const CONTROL_STOP_FILE: &str = "stop-control-receipt.preserves";

pub(in super::super) const CONTROL_INBOX_DIR: &str = "control/inbox";

pub(in super::super) const CONTROL_OUTBOX_DIR: &str = "control/outbox";

pub(in super::super) const CONTROL_INGRESS_DIR: &str = "control/iroh-ingress";

pub(in super::super) const CONTROL_SERVICE_DIR: &str = "control/service";

pub const DEFAULT_CONTROL_INGRESS_TOPIC: &str = "node-control";

pub const LOCAL_CONTROL_INGRESS_TRANSPORT: &str = "iroh-local-gossip";

pub const LIVE_CONTROL_INGRESS_TRANSPORT: &str = "iroh-gossip";

pub(in super::super) const CONTROL_LOCK_FILE: &str = "control/node.lock.preserves";

pub(in super::super) const CONTROL_SERVICE_LOCK_FILE: &str = "control/service/service.lock.preserves";

pub(in super::super) const IDENTITY_RECEIPT_FILE: &str = "identity-receipt.preserves";

pub(in super::super) const IDENTITY_FILE: &str = "identity.preserves";

pub(in super::super) const MAX_PENDING_CONTROL_REQUESTS: usize = 1024;

pub(in super::super) const MAX_CONTROL_LOOP_REQUESTS: u64 = 1024;

pub const DEFAULT_CONTROL_LOOP_REQUESTS: u64 = 64;

pub(in super::super) const MAX_CONTROL_SERVICE_TICKS: u64 = 4096;

pub(in super::super) const MAX_CONTROL_LIVE_LISTENER_EVENTS: u64 = 4096;

pub(in super::super) const MAX_CONTROL_LIVE_SEND_ATTEMPTS: u64 = 5;

pub(in super::super) const MAX_CONTROL_LIVE_SEND_TIMEOUT_MS: u64 = 60_000;

pub const DEFAULT_CONTROL_LIVE_SEND_ATTEMPTS: u64 = 1;

pub const DEFAULT_CONTROL_SERVICE_TICKS: u64 = 1;

/// Default wait between idle control-service ticks for direct CLI use.
pub const DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS: u64 = 1_000;

pub(in super::super) const MAX_CONTROL_SERVICE_TICK_INTERVAL_MS: u64 = 60_000;

pub const DEFAULT_CONTROL_LIVE_LISTENER_EVENTS: u64 = 1;

pub const DEFAULT_CONTROL_LIVE_LISTENER_TIMEOUT_MS: u64 = 250;

pub(in super::super) const LIVE_WORKFLOW_PROTOCOL_ID: &str = "proto:molten.node-control.live-workflow-bundle.v1";

pub(in super::super) const LIVE_WORKFLOW_PROTOCOL_SESSION_PREFIX: &str = "session:node-control-live-workflow:";

pub(in super::super) const LIVE_WORKFLOW_LIFECYCLE_DIAGNOSTIC_CAPACITY: usize = 24;

pub(in super::super) const LIVE_PROFILE_DIAGNOSTIC_CAPACITY: usize = 12;

const _: () = assert!(MAX_PENDING_CONTROL_REQUESTS > 0);

const _: () = assert!(MAX_CONTROL_LOOP_REQUESTS > 0);

const _: () = assert!(DEFAULT_CONTROL_LOOP_REQUESTS > 0);

const _: () = assert!(DEFAULT_CONTROL_LOOP_REQUESTS <= MAX_CONTROL_LOOP_REQUESTS);

const _: () = assert!(MAX_CONTROL_SERVICE_TICKS > 0);

const _: () = assert!(DEFAULT_CONTROL_SERVICE_TICKS > 0);

const _: () = assert!(DEFAULT_CONTROL_SERVICE_TICKS <= MAX_CONTROL_SERVICE_TICKS);

const _: () = assert!(DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS > 0);

const _: () = assert!(DEFAULT_CONTROL_SERVICE_TICK_INTERVAL_MS <= MAX_CONTROL_SERVICE_TICK_INTERVAL_MS);

const _: () = assert!(MAX_CONTROL_LIVE_LISTENER_EVENTS > 0);

const _: () = assert!(MAX_CONTROL_LIVE_SEND_ATTEMPTS > 0);

const _: () = assert!(MAX_CONTROL_LIVE_SEND_TIMEOUT_MS > 0);

const _: () = assert!(DEFAULT_CONTROL_LIVE_SEND_ATTEMPTS > 0);

const _: () = assert!(DEFAULT_CONTROL_LIVE_SEND_ATTEMPTS <= MAX_CONTROL_LIVE_SEND_ATTEMPTS);

const _: () = assert!(DEFAULT_CONTROL_LIVE_LISTENER_EVENTS <= MAX_CONTROL_LIVE_LISTENER_EVENTS);

const _: () = assert!(DEFAULT_CONTROL_LIVE_LISTENER_TIMEOUT_MS > 0);
