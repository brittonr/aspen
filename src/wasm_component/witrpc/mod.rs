//! Wasmtime 49 typed WIT RPC dispatcher (`molten-fabric-wit-rpc-v1`) with clean-room
//! `irpc`-inspired unified `Local` vs `Remote` typed channel surface, dedicated
//! `molten/fabric-wit-rpc/1` ALPN isolation, `b"MWR1"` byte-level stream discriminator,
//! zero `postcard`, and zero 0-RTT.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

pub mod callee;
pub mod channel;
pub mod dispatcher;
pub mod framing;

mod channel_facade {
    pub use super::callee::WasmtimeHandler;
    pub use super::channel::Local;
    pub use super::channel::LocalRpcServer;
    pub use super::channel::Remote;
    pub use super::channel::RemoteConnectionMeta;
    pub use super::channel::RpcClient;
    pub use super::channel::Transport;
    pub use super::channel::serve_framed_stream;
}

mod dispatcher_facade {
    pub use super::dispatcher::CalleeFuture;
    pub use super::dispatcher::CalleeHandler;
    pub use super::dispatcher::CalleeInvocation;
    pub use super::dispatcher::CalleeOutput;
    pub use super::dispatcher::Config;
    pub use super::dispatcher::RecordedRpcTranscript;
    pub use super::dispatcher::Router;
    pub use super::dispatcher::RpcCallInput;
    pub use super::dispatcher::RpcCallOutcome;
}

mod framing_facade {
    pub use super::framing::PooledAlpnKey;
    pub use super::framing::WireRequestFrame;
    pub use super::framing::WireResponseFrame;
    pub use super::framing::decode_request_frame;
    pub use super::framing::decode_response_frame;
    pub use super::framing::encode_request_frame;
    pub use super::framing::encode_response_frame;
    pub use super::framing::measure_dual_identity;
    pub use super::framing::read_framed_bytes;
    pub use super::framing::write_framed_bytes;
}

pub use self::channel_facade::*;
pub use self::dispatcher_facade::*;
pub use self::framing_facade::*;

#[cfg(test)]
mod tests;
