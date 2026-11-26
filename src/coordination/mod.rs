//! Coordination control-plane services.
//!
//! This slice keeps coordination mutations in an explicit control-plane state
//! machine. Ordinary actor/data-plane messages do not call into this module;
//! callers must present canonical coordination requests and receive receipts
//! with Raft/control-registry evidence before dataspace facts are reflected.
//! The vocabulary, committed state, fencing-token installation, and coordination
//! time core live in `molten-coordination-core`; this shell owns the live clock.

mod kernel;

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p017/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p009/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p010/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p018/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p011/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p003/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p012/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p004/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p021/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p013/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p005/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p022/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p016/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p019/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p020/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p006/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p014/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p008/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p007/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/coordination/parts/mod/p015/body.rs"));
