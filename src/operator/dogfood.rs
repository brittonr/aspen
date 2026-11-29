//! Operator dogfood workflow records and local-node runner.
//!
//! Text rendered by `operator_dogfood_summary` is a non-normative view. The
//! canonical pass/fail evidence is the Preserves report, checkpoint, and gate
//! receipt graph emitted by this module.

#[path = "dogfood/cairn_receipt.rs"]
pub mod cairn_receipt;

include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p000/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p018/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p001/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p002/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p003/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p004/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p005/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p006/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p019/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p020/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p007/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p008/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p021/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p009/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p010/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p011/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p012/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p013/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p014/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p015/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p016/body.rs"));
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/operator/parts/dogfood/p017/body.rs"));
