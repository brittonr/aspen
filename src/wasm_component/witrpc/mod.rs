//! Wasmtime 49 typed WIT RPC dispatcher (`molten-fabric-wit-rpc-v1`) with clean-room
//! `irpc`-inspired unified `Local` vs `Remote` typed channel surface, dedicated
//! `molten/fabric-wit-rpc/1` ALPN isolation, `b"MWR1"` byte-level stream discriminator,
//! zero `postcard`, and zero 0-RTT.
// r[impl molten.component_rpc.wasmtime49_pooled_wit_rpc]

pub mod callee;
pub mod channel;
pub mod dispatcher;
pub mod framing;

pub use callee::WasmtimeHandler;
pub use channel::Local;
pub use channel::LocalRpcServer;
pub use channel::Remote;
pub use channel::RemoteConnectionMeta;
pub use channel::RpcClient;
pub use channel::Transport;
pub use channel::serve_framed_stream;
pub use dispatcher::CalleeFuture;
pub use dispatcher::CalleeHandler;
pub use dispatcher::CalleeInvocation;
pub use dispatcher::CalleeOutput;
pub use dispatcher::Config;
pub use dispatcher::RecordedRpcTranscript;
pub use dispatcher::Router;
pub use dispatcher::RpcCallInput;
pub use dispatcher::RpcCallOutcome;
pub use framing::PooledAlpnKey;
pub use framing::WireRequestFrame;
pub use framing::WireResponseFrame;
pub use framing::decode_request_frame;
pub use framing::decode_response_frame;
pub use framing::encode_request_frame;
pub use framing::encode_response_frame;
pub use framing::measure_dual_identity;
pub use framing::read_framed_bytes;
pub use framing::write_framed_bytes;

#[cfg(test)]
mod tests;
