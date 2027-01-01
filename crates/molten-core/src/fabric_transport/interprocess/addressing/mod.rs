//! Cross-process endpoint descriptors, locators, and their admission artifacts.

use super::*;
#[cfg(not(any(feature = "std", test)))]
#[allow(unused_imports)]
use crate::no_std_prelude::*;

mod checks;
mod publish;

pub use publish::*;

const IROH_ENDPOINT_PREFIX: &str = "iroh:";
const IP_LOCATOR_PREFIX: &str = "ip:";
const RELAY_LOCATOR_PREFIX: &str = "relay:";
const CUSTOM_LOCATOR_PREFIX: &str = "custom:";
const FORBIDDEN_SECRET_MARKERS: [&str; 5] = ["private-key", "secret-key", "seed:", "bearer:", "token:"];
const FORBIDDEN_HANDLE_MARKERS: [&str; 5] = ["iroh::", "quic::", "socket:", "executor:", "raw-handle:"];

mod descriptors {
    #[cfg(not(any(feature = "std", test)))]
    #[allow(unused_imports)]
    use crate::no_std_prelude::*;
    pub const CROSS_PROCESS_ENDPOINT_SCHEMA: &str = "molten.fabric.transport.cross-process-endpoint.v1";
    pub const MAX_ENDPOINT_LOCATORS: usize = 16;
    pub const MAX_ENDPOINT_LOCATOR_BYTES: usize = 512;

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum EndpointParticipantRole {
        Listener,
        Client,
    }

    impl EndpointParticipantRole {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Listener => "listener",
                Self::Client => "client",
            }
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
    #[octet::sealed_enum]
    pub enum EndpointLocatorClass {
        Ip,
        Relay,
        Custom,
        Private,
    }

    impl EndpointLocatorClass {
        pub const fn as_str(self) -> &'static str {
            match self {
                Self::Ip => "ip",
                Self::Relay => "relay",
                Self::Custom => "custom",
                Self::Private => "private",
            }
        }
    }

    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct EndpointLocator {
        pub class: EndpointLocatorClass,
        pub value: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EndpointDisclosurePolicy {
        pub explicit_handoff_classes: Vec<EndpointLocatorClass>,
        pub default_readback_redacted: bool,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EndpointValidityCohort {
        pub cohort_ref: String,
        pub not_before_tick: u64,
        pub expires_at_tick: u64,
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct EndpointResourceBounds {
        pub max_sessions: u64,
        pub max_frame_bytes: u64,
        pub max_queued_bytes: u64,
        pub max_inflight_bytes: u64,
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessEndpointDescriptor {
    pub schema: String,
    pub descriptor_ref: String,
    pub profile_id: String,
    pub profile_ref: String,
    pub protocol_id: String,
    pub protocol_version: String,
    pub alpn: String,
    pub extension_id: String,
    pub service_id: String,
    pub generation: u64,
    pub public_endpoint_identity: String,
    pub listener_identity_ref: String,
    pub expected_peer_context_ref: String,
    pub locator_cohort_ref: String,
    pub locators: Vec<EndpointLocator>,
    pub disclosure: EndpointDisclosurePolicy,
    pub framing_profile_ref: String,
    pub resources: EndpointResourceBounds,
    pub validity: EndpointValidityCohort,
    pub non_claims: Vec<TransportNonClaim>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointAdmissionState {
    pub registration_active: bool,
    pub transport_capability_active: bool,
    pub protocol_capability_active: bool,
    pub profile_active: bool,
    pub listener_ready: bool,
}

impl EndpointAdmissionState {
    pub const fn fully_active() -> Self {
        Self {
            registration_active: true,
            transport_capability_active: true,
            protocol_capability_active: true,
            profile_active: true,
            listener_ready: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedEndpointBinding {
    pub profile_id: String,
    pub profile_ref: String,
    pub protocol_id: String,
    pub protocol_version: String,
    pub alpn: String,
    pub extension_id: String,
    pub service_id: String,
    pub generation: u64,
    pub public_endpoint_identity: String,
    pub listener_identity_ref: String,
    pub peer_context_ref: String,
    pub observed_tick: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointDialPlan {
    pub descriptor_ref: String,
    pub public_endpoint_identity: String,
    pub locators: Vec<EndpointLocator>,
    pub profile_id: String,
    pub protocol_id: String,
    pub alpn: String,
    pub service_id: String,
    pub generation: u64,
    pub peer_context_ref: String,
    pub resources: EndpointResourceBounds,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointStatusReadback {
    pub descriptor_ref: String,
    pub public_endpoint_identity: String,
    pub profile_id: String,
    pub protocol_id: String,
    pub service_id: String,
    pub generation: u64,
    pub locator_cohort_ref: String,
    pub locator_classes: Vec<EndpointLocatorClass>,
    pub validity_cohort_ref: String,
    pub non_claims: Vec<TransportNonClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EndpointExportPlan {
    pub descriptor: CrossProcessEndpointDescriptor,
    pub status: EndpointStatusReadback,
}

pub use descriptors::*;
