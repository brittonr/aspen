//! Product-owned carrier contract. Decoding never authorizes an effect.

mod bounds;
mod declaration;
pub mod host;
mod intake;
mod reply;

mod ops_facade {
    pub use super::declaration::host_world;
    pub use super::intake::decode_host_request;
    pub use super::intake::encode_host_request;
    pub use super::reply::decode_host_response;
    pub use super::reply::encode_host_response;
}

mod consts_facade {
    pub use molten_wasm_policy_core::component::profile::HOST_PROFILE_ID;
    pub use molten_wasm_policy_core::component::profile::HOST_REQUEST_IMPORT;
    pub use molten_wasm_policy_core::component::profile::HOST_WIT_PACKAGE;
    pub use molten_wasm_policy_core::component::profile::HOST_WIT_SOURCE_REF;
    pub use molten_wasm_policy_core::component::profile::HOST_WIT_WORLD;

    pub const HOST_REQUEST_SCHEMA: &str = "molten.component-effect-request.v1";
    pub const HOST_RESPONSE_SCHEMA: &str = "molten.component-effect-response.v1";
    pub const HOST_PAYLOAD_BYTES: u64 = 65_536;
    pub const HOST_MAX_DEPTH: u64 = 32;
    pub const HOST_MAX_NODES: u64 = 4_096;
    pub const HOST_BLOB_CAPABILITY: &str = "hostcall:blob-get";
}

pub use self::consts_facade::*;
pub use self::ops_facade::*;

/// Guest assertions, not an admission or a grant of current authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostRequest {
    pub(super) generation: u64,
    pub(super) incarnation: u64,
    pub(super) sequence: u64,
    pub(super) grant: super::admission::ImportGrant,
    pub(super) effect: crate::actions::EffectRequest,
    pub(super) payload: preserves::IOValue,
    pub(super) request_ref: String,
}

impl HostRequest {
    pub const fn generation(&self) -> u64 {
        self.generation
    }
    pub const fn incarnation(&self) -> u64 {
        self.incarnation
    }
    pub const fn sequence(&self) -> u64 {
        self.sequence
    }
    pub const fn grant(&self) -> &super::admission::ImportGrant {
        &self.grant
    }
    pub const fn effect(&self) -> &crate::actions::EffectRequest {
        &self.effect
    }
    pub const fn payload(&self) -> &preserves::IOValue {
        &self.payload
    }
    pub fn request_ref(&self) -> &str {
        &self.request_ref
    }
}

pub struct HostRequestInput<'a> {
    pub generation: u64,
    pub incarnation: u64,
    pub sequence: u64,
    pub grant: &'a super::admission::ImportGrant,
    pub effect: &'a preserves::IOValue,
    pub payload: &'a preserves::IOValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostResponse {
    pub(super) request_ref: String,
    pub(super) response: crate::actions::EffectResponse,
    pub(super) output: Option<preserves::IOValue>,
}

impl HostResponse {
    pub fn request_ref(&self) -> &str {
        &self.request_ref
    }
    pub const fn response(&self) -> &crate::actions::EffectResponse {
        &self.response
    }
    pub const fn output(&self) -> Option<&preserves::IOValue> {
        self.output.as_ref()
    }
}

pub struct HostResponseInput<'a> {
    pub request: &'a HostRequest,
    pub response: &'a preserves::IOValue,
    pub output: Option<&'a preserves::IOValue>,
}

fn invalid(message: impl Into<String>) -> super::model::Denial {
    super::model::Denial::classified(super::model::DenialClass::InvalidPreservesPayload, message)
}

fn convert(error: crate::failures::Failure) -> super::model::Denial {
    invalid(error.to_string())
}

fn bounded(bytes: &[u8]) -> super::model::Result<()> {
    bounds::check(bytes)
}

#[cfg(test)]
mod tests;
