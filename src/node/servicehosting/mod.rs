//! Capability-rooted durable orchestration of actual admitted native services.

mod codec;
mod groups;
pub mod native;
pub mod preview;
mod store;
mod work;

mod limits {
    pub const MAX_HOST_GROUPS: usize = 32;
    pub const MAX_HOST_MEMBERS: usize = 64;
    pub const MAX_HOST_WORK: usize = 256;
    pub const MAX_HOST_WORK_MIGRATIONS: usize = 8;
    pub const MAX_HOST_PAYLOAD_BYTES: usize = 262_144;
}

mod ports {
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct OperationRequest {
        pub operation: String,
        pub subject: String,
        pub logical_tick: u64,
        pub state_ref: String,
        pub input_ref: String,
    }

    /// Implementations must check current authority, not merely parse a reference.
    pub trait AuthorityPort {
        fn admit(&mut self, request: &OperationRequest) -> crate::failures::Result<String>;
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum RuntimeAction {
        Start,
        Stop,
        Fence,
        Restart,
        Recover,
        Drain,
        Checkpoint,
        Upgrade { admission_ref: String },
    }

    pub struct NativeEffectRouteInput<'a> {
        pub instance: &'a crate::system_extension::GuestInstanceRecord,
        pub callback: &'a crate::system_extension::CallbackReceipt,
        pub group_id: Option<&'a str>,
    }

    pub trait NativeEffectRouter: crate::system_extension::FabricEffectPort + Send {
        fn admit(&mut self, input: NativeEffectRouteInput<'_>) -> crate::failures::Result<()>;
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    #[octet::sealed_enum]
    pub enum NativeEffectDisposition {
        NotRequested,
        Unrouted,
        Completed(Vec<String>),
    }

    pub struct RuntimeDelivery {
        pub admission: crate::system_extension::GuestIngressAdmission,
        pub dispatch: crate::system_extension::DispatchResult,
        pub effects: NativeEffectDisposition,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MigrationQuery<'a> {
        pub member: &'a str,
        pub migration_ref: &'a str,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MemberAdmission<'a> {
        pub member: &'a str,
        pub admission_ref: &'a str,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct MemberWork<'a> {
        pub member: &'a str,
        pub work_ref: &'a str,
    }

    pub trait RuntimePort {
        fn instance(&self, member: &str) -> crate::failures::Result<crate::system_extension::GuestInstanceRecord>;
        fn apply(
            &mut self,
            member: &str,
            action: &RuntimeAction,
            logical_tick: u64,
        ) -> crate::failures::Result<crate::system_extension::GuestInstanceRecord>;
        fn deliver(
            &mut self,
            member: &str,
            ingress: &crate::system_extension::GuestIngressEnvelope,
            logical_tick: u64,
        ) -> crate::failures::Result<RuntimeDelivery>;
        fn migration(&mut self, query: MigrationQuery<'_>) -> crate::failures::Result<preserves::IOValue>;
    }
}

pub(crate) struct OperationSpec<'a> {
    pub(crate) operation: &'a str,
    pub(crate) subject: &'a str,
    pub(crate) input_ref: &'a str,
}

pub use self::limits::*;
pub use self::ports::*;

pub struct Host<A, R> {
    store: store::Database,
    authority: A,
    runtime: R,
    state: State,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct State {
    revision: u64,
    groups: std::collections::BTreeMap<String, Group>,
    members: std::collections::BTreeMap<String, crate::system_extension::GuestInstanceRecord>,
    work: std::collections::BTreeMap<String, Work>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    declaration: crate::system_extension::RecoveryGroupDeclaration,
    history: Vec<crate::system_extension::RecoveryAttempt>,
    last_tick: u64,
    admission_ref: String,
    pending: Vec<Action>,
    is_terminal: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Action {
    member: String,
    kind: RuntimeAction,
    before: crate::system_extension::GuestInstanceRecord,
    is_attempted: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Work {
    member: String,
    presentation: crate::system_extension::WorkPresentation,
    payload: crate::system_extension::GuestCallbackValue,
    claim: Option<crate::system_extension::DeliveryClaim>,
    state: WorkState,
    receipt_ref: Option<String>,
    migrations: Vec<WorkMigration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct WorkMigration {
    source: crate::system_extension::WorkPresentation,
    source_payload_ref: String,
    migration_ref: String,
    admission_ref: String,
}

pub struct MigratedWorkInput {
    pub work_ref: String,
    pub migration_ref: String,
    pub payload: crate::system_extension::GuestCallbackValue,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[octet::sealed_enum]
pub enum WorkState {
    Pending,
    Claimed,
    Unknown,
    Completed,
}

pub struct DeliveryInput {
    pub member: String,
    pub presentation: crate::system_extension::WorkPresentation,
    pub claim_ref: Option<String>,
    pub ingress: crate::system_extension::GuestIngressEnvelope,
    pub logical_tick: u64,
}

fn invalid(message: impl Into<String>) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(message)
}
