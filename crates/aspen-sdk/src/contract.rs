//! Guest component descriptor, [`ActorHandler`]/[`ServiceHandler`] traits, and canonical
//! `aspen:fabric@1.0.0#invoke` dispatcher.
// r[impl molten.wasm_component.official_aspen_sdk]

use alloc::string::ToString;

use crate::wire::PreservesCodec;

/// Whether a guest component is packaged as an actor or a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum ComponentKind {
    Actor,
    Service,
}

impl ComponentKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Actor => "actor",
            Self::Service => "service",
        }
    }
}

/// Closed set of six capability interfaces exposed by `aspen:fabric@1.0.0`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[octet::sealed_enum]
pub enum FabricInterface {
    Dataspace,
    Actor,
    State,
    Blob,
    Time,
    Telemetry,
}

impl FabricInterface {
    pub const ALL: [Self; 6] = [
        Self::Dataspace,
        Self::Actor,
        Self::State,
        Self::Blob,
        Self::Time,
        Self::Telemetry,
    ];

    #[must_use]
    pub const fn wit_import(self) -> &'static str {
        match self {
            Self::Dataspace => "aspen:fabric/dataspace@1.0.0",
            Self::Actor => "aspen:fabric/actor@1.0.0",
            Self::State => "aspen:fabric/state@1.0.0",
            Self::Blob => "aspen:fabric/blob@1.0.0",
            Self::Time => "aspen:fabric/time@1.0.0",
            Self::Telemetry => "aspen:fabric/telemetry@1.0.0",
        }
    }
}

/// Static component metadata emitted by `#[aspen_sdk::actor]` and `#[aspen_sdk::service]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ComponentDescriptor {
    pub name: &'static str,
    pub kind: ComponentKind,
    pub wit_package: &'static str,
    pub wit_world: &'static str,
    pub required_interfaces: &'static [FabricInterface],
}

/// Typed guest actor contract for `aspen:fabric@1.0.0`.
pub trait ActorHandler {
    type Input: PreservesCodec;
    type Output: PreservesCodec;
    type Error: core::fmt::Display;

    fn descriptor(&self) -> ComponentDescriptor;

    /// Execute one bounded actor turn against the host capability context.
    ///
    /// # Errors
    /// Returns a handler error which [`dispatch_invoke`] surfaces explicitly without fallback.
    fn handle(
        &mut self,
        ctx: &mut crate::turn::ActorContext<'_>,
        input: Self::Input,
    ) -> Result<Self::Output, Self::Error>;
}

/// Companion marker trait implemented by `#[aspen_sdk::service]`.
pub trait ServiceHandler: ActorHandler {
    fn service_descriptor(&self) -> ComponentDescriptor;
}

/// Canonical byte-level entrypoint matching `export invoke: func(input: preserves-payload) ->
/// result<preserves-payload, string>`.
///
/// Decodes `raw_input` strictly under `DEFAULT_DECODE_LIMITS`, invokes `handler`, and encodes the
/// canonical packed Preserves reply bytes.
///
/// # Errors
/// Returns a deterministic error string on non-canonical input or explicit handler error.
pub fn dispatch_invoke<H: ActorHandler>(
    handler: &mut H,
    ctx: &mut crate::turn::ActorContext<'_>,
    raw_input: &[u8],
) -> Result<alloc::vec::Vec<u8>, alloc::string::String> {
    let input = H::Input::from_canonical_bytes(raw_input).map_err(|err| err.to_string())?;
    let output = handler.handle(ctx, input).map_err(|err| err.to_string())?;
    Ok(output.to_canonical_bytes())
}
