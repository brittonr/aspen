// r[impl molten.system_extension.native_host.callback_protocol]
// r[impl molten.system_extension.native_host.execution]
// r[impl molten.system_extension.native_host.value_protocol]
pub const NATIVE_HOST_PROFILE_SCHEMA: &str = "molten.system-extension.native-host-profile.v2";
pub const NATIVE_EXECUTABLE_EVIDENCE_SCHEMA: &str = "molten.system-extension.native-executable-evidence.v2";
pub const NATIVE_CALLBACK_ENVELOPE_SCHEMA: &str = "molten.system-extension.native-callback-envelope.v3";
pub const NATIVE_CALLBACK_OUTCOME_SCHEMA: &str = "molten.system-extension.native-callback-outcome.v3";
pub const NATIVE_INSTANCE_STATE_SCHEMA: &str = "molten.system-extension.native-instance-state.v3";
pub const NATIVE_OPERATION_SCHEMA: &str = "molten.system-extension.native-operation.v2";
pub const NATIVE_INGRESS_SCHEMA: &str = "molten.system-extension.native-ingress.v2";
pub const NATIVE_STATUS_SCHEMA: &str = "molten.system-extension.native-status.v2";
pub const NATIVE_ALPN: &str = "molten/system-extension/native/v3";
pub const NATIVE_FRAMING: &str = "preserves-packed-materialized-values-v2";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum GuestDaemonNonClaim {
    Sandboxing,
    Hermeticity,
    ExecutableTrust,
    CallbackCorrectness,
    EffectSuccess,
    ValueMeaning,
    ValueDurability,
    TransportDelivery,
    DistributedAvailability,
    ProductionReadiness,
}

impl GuestDaemonNonClaim {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sandboxing => "does-not-prove-sandboxing",
            Self::Hermeticity => "does-not-prove-hermeticity",
            Self::ExecutableTrust => "does-not-prove-executable-trust",
            Self::CallbackCorrectness => "does-not-prove-callback-correctness",
            Self::EffectSuccess => "does-not-prove-effect-success",
            Self::ValueMeaning => "does-not-prove-value-meaning",
            Self::ValueDurability => "does-not-prove-value-durability",
            Self::TransportDelivery => "does-not-prove-transport-delivery",
            Self::DistributedAvailability => "does-not-prove-distributed-availability",
            Self::ProductionReadiness => "does-not-prove-production-readiness",
        }
    }
}

const REQUIRED_NATIVE_HOST_NON_CLAIM_COUNT: usize = 10;

pub const REQUIRED_NATIVE_HOST_NON_CLAIMS: [GuestDaemonNonClaim; REQUIRED_NATIVE_HOST_NON_CLAIM_COUNT] = [
    GuestDaemonNonClaim::Sandboxing,
    GuestDaemonNonClaim::Hermeticity,
    GuestDaemonNonClaim::ExecutableTrust,
    GuestDaemonNonClaim::CallbackCorrectness,
    GuestDaemonNonClaim::EffectSuccess,
    GuestDaemonNonClaim::ValueMeaning,
    GuestDaemonNonClaim::ValueDurability,
    GuestDaemonNonClaim::TransportDelivery,
    GuestDaemonNonClaim::DistributedAvailability,
    GuestDaemonNonClaim::ProductionReadiness,
];
