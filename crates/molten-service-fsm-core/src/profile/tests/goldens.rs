//! The node profile resolution refs and failures the `molten` shell produced before extraction.
//!
//! Every ref and message below was produced by the shell's `IOValue` implementation of the same
//! scenario before the code moved into this kernel; a changed value is a bug in the port.
//! Data only: the kernel parity tests and the root facade tests both mount this file.

/// `(label, decision, node config ref, resolution ref, profile ref)`; the profile metadata refs
/// are the profile ref followed by the resolution ref.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(super) const RESOLUTIONS: &[(&str, &str, &str, &str, &str)] = &[
    (
        "backed",
        "pass",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:0f5a2ae77eb03c327bbbeab2b769732483c827e7b63447ff0dca50f65e0c3d07",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "development-override",
        "pass",
        "blake3:cb5bf0235c57bb4dc247c4b7ac5aa55083514809647558bd99b4aadb9eebb999",
        "blake3:4d4902c9be391d7ec7e381ae48552569528a06070e4ea6e0d64ce86d2f70330d",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "release-override",
        "deny",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:0a066ce14c72425e6a7d4587d4b4655d6a9be2f233b7ad36112e448bcb5d94c5",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "tampered",
        "deny",
        "blake3:6d1854c03c2669160f95ef2d8d98c7c4f199a8782530ca6384bf49bcf750b2e2",
        "blake3:e78702b7723971f3ca5f745dabb3ee9f91a4f9485c74a4fe350dfc750a1dd601",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "development-adapter-policy-override",
        "pass",
        "blake3:184e65a364c0cf68dfaf2a008560aad76ba05e63f67e2caa0d769b8d76571fc0",
        "blake3:b53c43ce5b5c7b841e07aa49b66982c5dc30d3411f13e1951755bcdb292974b1",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "release-policy-adapter-override",
        "deny",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:3c655c3ae373a97df954be5caae77cb4e72b5a692c4d5172862007ec50ea28dc",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "missing-adapters",
        "deny",
        "blake3:854630b7b9ab5ec3d6102e6465d571a28a0ddb038f8b708293be9aad0892006b",
        "blake3:b70279117fd17ce53e94e75c0f081e8a9581e5a7f42e331adab9f7d70f252c9c",
        "blake3:361d8a74a9e6efc82451ccd408f78d75bbf1e94a64acd3bd2705858d4b8deaa2",
    ),
    (
        "local-default",
        "pass",
        "blake3:1693d59b6bc3e7d5fc525f0e0cd51bc3f17915fe47770a0ef065effb2a362c19",
        "blake3:e605dd04752fb9c4e41ac33d6fad14be97ea536af5a1f22f5cf56601619f6100",
        "blake3:3424345eded586ae586437167efcc4855d58ef1d6ef6f7f9803a46ac351c87f1",
    ),
];

/// `(label, shell failure message)` of every input the validators reject.
pub(super) const REJECTIONS: &[(&str, &str)] = &[
    ("bad-tier", "unsupported node profile tier bogus"),
    ("bad-source-kind", "unsupported node profile source kind bogus"),
    ("empty-schema-id", "node profile schema id must not be empty"),
    (
        "bad-identity",
        "invalid node profile identity ref blake3:short: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short",
    ),
    ("bad-override-field", "unsupported node profile override field bogus"),
    ("too-many-adapters", "node profile adapters count 24 exceeds maximum 16"),
    ("bad-adapter-name", "node adapter name bad name must use ascii alphanumeric, '-', or '_'"),
    ("empty-adapter-ref", "node adapter profile ref cannot be empty"),
    ("local-no-adapters", "node config requires explicit adapter profiles"),
    (
        "local-bad-policy",
        "invalid local node policy ref nope: invalid harness artifact: content ref must start with blake3:, got nope",
    ),
    (
        "bad-override-state-root",
        "invalid node profile override state root ref blake3:00: invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:00",
    ),
];
