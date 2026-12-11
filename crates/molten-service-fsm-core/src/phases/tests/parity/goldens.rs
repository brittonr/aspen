//! The refs and denial messages the shell produced before the extraction (`fsm-parity-lifecycle`).
//!
//! Shared by the kernel parity tests and the `molten` shell's facade parity tests.

/// `(fixture, blake3 ref)` for every canonical record the parity fixtures build.
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;
pub(crate) const LIFECYCLE_REFS: &[(&str, &str)] = &[
    ("backoff.default", "blake3:f032ed061ece8aa96813379b48082c8808987f5c42e385e3738ec67294debf34"),
    ("cleanup.full.pass", "blake3:36a59fcf2ba1dba7bf802728620d937755f118bbb253c4dd8fc631ed929e9cce"),
    ("cleanup.idempotent.pass", "blake3:e72a220e8b970c1da2e13eba31421629c1b998ac46299fb0a08d5a137248e933"),
    ("cleanup.non-owned.deny", "blake3:72ebab65e59adbf787702467d0c99ea3736acb379559fe798ff6e3bdb14fc7ca"),
    ("cleanup.stale.deny", "blake3:ede76ecce3906e5c78d64da105050199ce0f306f1bd75d6f486e1f58552b24ea"),
    ("monitor.no-policy.deny", "blake3:4cbfc751c0dbd0f858a983f57ad2c26886675117cc318efdcd9fb20b77f75972"),
    ("monitor.pass.pass", "blake3:2a61c452ce6dd737678297518572fea3230c6f6e05119c740e6bee0343712877"),
    ("probe.readiness", "blake3:91dd3359bf9ed5d0a095c46d2dd0d56262c1dbca7aed9664b7ecef70e628210d"),
    ("probe.shutdown", "blake3:0daef275de23a9352f1d3e8a50d0acd3fd6c67d4c56f02971fe574a52dac71dc"),
    ("receipt.combined.deny", "blake3:65b2179179df66a97675f31a3df9c3ec93881d93c6d3458b6fabaf393d36c5ce"),
    ("receipt.escape.pass", "blake3:2e95b590f42e2f5e4a76c2afc6a2ad43dcda9a8dc9fd46a676ac6ba6b911a8fc"),
    ("receipt.full.pass", "blake3:059d816f30aae5435a5069ad323427abb37184e6bbb8054dc3d3880a6d8ec81f"),
    ("receipt.handler.pass", "blake3:d726fafc5c83469ab19be0df23c6eb0ce9a736cbefeb8f873f8decd280afd4e1"),
    ("receipt.job.pass", "blake3:4732c9d4575a8a88d23bd40d1fa13b18e2b871ad1536aa1e0bf6d32a88345d85"),
    ("receipt.jump.deny", "blake3:ffbaf3b3a6d20e4a13b4ffd4644e77796cb271238da105578faf2a30a6509ee1"),
    ("receipt.mismatch.deny", "blake3:5d5e6c19d6f9f97e44f608932856c1f2c7760d3f85ff006044a0122a0121b774"),
    ("receipt.session.pass", "blake3:49568afdc9c5857d59e17c73b535b31b3cee1b50a22699ff5bc103c8eee7bd11"),
    ("receipt.spawn.pass", "blake3:ca0c1c3d267408de7302c18723ef5bdff41f6eb2327301f3db011262333d48bc"),
    ("receipt.vat.pass", "blake3:b7fb33e9c0ff573a649a71252480d461f8227d9a9abcdc8d1f788514d8c07154"),
    (
        "service-assertion.demand.none",
        "blake3:cda85bbdaa5cf423bc2d472057e978cdb6dcca7aafb0b27f3b2f89d83045fdff",
    ),
    (
        "service-assertion.demand.target",
        "blake3:b91bf2fc8488085e57044710d9ad178a492e8f54ee2b6e8943db9b3fd5268472",
    ),
    (
        "service-assertion.dependency.none",
        "blake3:fe0f5155ae301f86bc05d54cf97a8a9b4f4d6fa618f0f294f04da660423905b1",
    ),
    (
        "service-assertion.dependency.target",
        "blake3:e7a3b5dd13ad1f468cef230d5d1be02c0eafe4c0d42033733350dffe27d323b4",
    ),
    (
        "service-assertion.exposed-ref.none",
        "blake3:7dd93a5fea50f8157e3deb8a35a2341d279cc1e246aae1f108ac56e42be3cf14",
    ),
    (
        "service-assertion.exposed-ref.target",
        "blake3:a9c4ed0ab40a0968fc9e9807112817d7743c45b3ea0bf944ccc4c6453b77fdcf",
    ),
    (
        "service-assertion.failure.none",
        "blake3:30c41993610c5190e8ce337f0e662000bae7e551643b0af8eabf6b2c79582f36",
    ),
    (
        "service-assertion.failure.target",
        "blake3:97f998016143a9ac12967aa4d8cd3489742bf96b587ae499f64e008ce533f7f1",
    ),
    (
        "service-assertion.ready.none",
        "blake3:a1008ad899259fc740e811188e6eb90f18d271c565e93a34ab80ffde7a0a5c3d",
    ),
    (
        "service-assertion.ready.target",
        "blake3:28e0dc6839178242cda5943a850e2ea9ab7be411ff8d2094322cae01a7a1ec7e",
    ),
    (
        "service-assertion.restart.none",
        "blake3:d3b4c9d8f68b2f0d25665f2c8c438c368cb77d2eea23533d646d1cd0f3ed2647",
    ),
    (
        "service-assertion.restart.target",
        "blake3:c7f7f6befe44c5bab276101d13ef5f1b0d39d63157606c60b9637ee8fc1b6596",
    ),
    (
        "service-assertion.stop.none",
        "blake3:5dc6cfc742b0c40cafc5ee5fb406a911ee6984f3493a234aff7914a765e36364",
    ),
    (
        "service-assertion.stop.target",
        "blake3:ece778f2791e74a3e1b6ca8edb0ebae2ce0e873dbd674a7ddd0b8f217e46cfe2",
    ),
    (
        "service-demand.readiness",
        "blake3:59d2e6ab2b7e73a33a1ab9811c3fc08ff2501e73fdf7744ae57405c0f849030b",
    ),
    (
        "supervisor.bounded.restart",
        "blake3:a83f3d75eafff6bb9ed278b0d0bba0e3d9c5acb71ad41f584c0afd6c029d585b",
    ),
    (
        "supervisor.exhausted.deny",
        "blake3:144f7b0a4ef330846a6c491e3e8edd2e325663e43bd5bf5a961dd51d59c57b13",
    ),
    ("supervisor.never.deny", "blake3:c5382b66a69171a83b2bdcdafdb34eaf7b57197b6527d1a0987235a67836abcd"),
    (
        "supervisor.no-window.deny",
        "blake3:275765f0aee44866b4eedfe7ef1c2a3673b9aca2fac90382145c632132d75e90",
    ),
    (
        "supervisor.one-for-one.restart",
        "blake3:9c595b2bdf87940bb9c03d59059d18675b0352080f7d3708991f448ffc35f31f",
    ),
    ("supervisor.outside.deny", "blake3:00689f3c4b95475eb77063a1524538d324cebf2a21b3cebc3924027f6fb4cc0e"),
    ("trace.combined", "blake3:8a0a4eb66afd88842a0704ccc71519c345d82d3905df3ce1ddd1740d29a4db70"),
    ("trace.escape", "blake3:3e349708b6d1777694c1e26cab3da4408eaf54be0ff3355ea00e9924fcc16d67"),
    ("trace.full", "blake3:dc6bd11c5a9bcb376d12cc3c5e2f27c9996ea6e5a0162e308165782bf4163bec"),
    ("trace.handler", "blake3:e85f12fea9febdf1a4ecafb5febcb054e0810b4274d70eeb81d83760b71667e2"),
    ("trace.job", "blake3:84dde58060f85857e20ab6fb7347d2fb80e046f8ab79177f4c6b7a89641eb692"),
    ("trace.jump", "blake3:5d852012e677686475419fcab4a493038d24332adb128a698130029bccb9f226"),
    ("trace.mismatch", "blake3:d0911647476b5f35758d32cc4d7eeec643a93fd7e053bd647bae4e6d803a5e56"),
    ("trace.session", "blake3:108a9e5f89ae0e821ba1afe7fe1830241e6a710a5ff859f434eba925c01d381f"),
    ("trace.spawn", "blake3:36ec4165474da46dda1fe2a469c5e08a079292dcc5a5fdba91c657f87a419585"),
    ("trace.vat", "blake3:d78238f799e79f2b9ba5d782e287a39ea19f3c1b2bf441a396762ca0cc13c39a"),
    ("transition.combined", "blake3:79c3c7238dd4be559aeefe5864f4bc258acdc13bc9158b3fa3a1ed2afc295eff"),
    ("transition.escape", "blake3:ea33b18c38335974974e45cf7fd654ee75ffd74e3d6fa5ec3d4f999ee0986d01"),
    ("transition.full", "blake3:4c702ded0a197a25740fb79395e482942b517e8107b5e2520bdf9f59eb93e3ac"),
    ("transition.handler", "blake3:dfdc283ba757cb01f28852e3b5aaa6882ae2462074037d60fb26775931e98c30"),
    ("transition.job", "blake3:a8aa9afdc6233e3954cf00f3a8d821f5a0317c443f79cad8e98d6dd98302c0a5"),
    ("transition.jump", "blake3:06bf502d15f776c41e91a89f9808abeabb80d06ffe3f686fc6e85984a480058e"),
    ("transition.mismatch", "blake3:218412a3a4eb55893cba76e902204c0da070e0026cab67f06e164652c3514faf"),
    ("transition.session", "blake3:598072ff101b3114f5a4e4c271e318e502688ccfded8123fd1d1db9f3c7c1935"),
    ("transition.spawn", "blake3:14ad1950d16037ce591cedee23b49c4faac0ff663c0fa45563b5016c0c5ad36c"),
    ("transition.vat", "blake3:957d0af255835eb3564667703ea56e4b6b773c702066cb638747c5dc00deb239"),
    (
        "turn-failure.mutated.deny",
        "blake3:f36c510c07fdc84cedf4cb60e647eefd51dc39f6d552a94ca10581ac70142629",
    ),
    (
        "turn-failure.one-shot.pass",
        "blake3:55ba23204b11771a1799145f0d14ffc387de122e6a3f69c276fe2822b704a8bb",
    ),
    (
        "turn-failure.retract.pass",
        "blake3:fcd03b3e064795eb146ccabb249200e3e7ae59ba2f675e8c90ee24c3f1cb6223",
    ),
    (
        "turn-failure.rollback.pass",
        "blake3:28ef00b55dc384acb87e66a9a262292b098ad3ee52b8d1c11116974eff294533",
    ),
    ("turn-failure.send.pass", "blake3:58566f1162c1440d6aa662aa4403e4e3e05a92a73fbd038cbd13de50398d536f"),
];

/// `(case, shell Failure display)` for every malformed transition or receipt the validator denies.
pub(crate) const LIFECYCLE_DENIALS: &[(&str, &str)] = &[
    ("receipt.checks", "invalid harness artifact: lifecycle receipt checks mismatch"),
    ("receipt.decision", "invalid harness artifact: lifecycle receipt decision must be pass or deny"),
    ("receipt.diagnostics-bound", "invalid harness artifact: lifecycle receipt diagnostics exceed bound"),
    ("receipt.hash", "invalid harness artifact: lifecycle receipt hash mismatch"),
    (
        "receipt.label",
        "invalid harness artifact: expected <lifecycle-transition-receipt-v1 ...> with arity 5",
    ),
    (
        "receipt.schema",
        "invalid harness artifact: expected lifecycle transition receipt schema molten.lifecycle.transition-receipt.v1, got wrong",
    ),
    ("receipt.transition-mismatch", "invalid harness artifact: lifecycle receipt transition ref mismatch"),
    (
        "receipt.transition-ref",
        "invalid harness artifact: content ref must start with blake3:, got not-a-ref",
    ),
    ("transition.action-symbol", "invalid harness artifact: expected string for action"),
    ("transition.action-unknown", "invalid harness artifact: unknown lifecycle action jump"),
    ("transition.cause-blank", "invalid harness artifact: lifecycle transition cause must be non-empty"),
    ("transition.checks", "invalid harness artifact: lifecycle transition checks mismatch"),
    ("transition.entity-arity", "invalid harness artifact: expected <entity ...> field with arity 2"),
    ("transition.entity-id-symbol", "invalid harness artifact: expected string for entity id"),
    ("transition.entity-kind", "invalid harness artifact: unknown lifecycle entity kind robot"),
    ("transition.label", "invalid harness artifact: expected <lifecycle-transition-v1 ...> with arity 11"),
    ("transition.policy-item", "invalid harness artifact: expected string for policy"),
    ("transition.policy-not-sequence", "invalid harness artifact: expected sequence for policy"),
    ("transition.policy-set", "invalid harness artifact: expected sequence for policy"),
    // The pre-extraction `validate_refs` text (`src/lifecycle/parts/mod/p002/body.rs` at 76f2efeb5).
    ("transition.policy-unsorted", "invalid harness artifact: policy refs must be sorted and unique"),
    (
        "transition.schema",
        "invalid harness artifact: expected lifecycle transition schema molten.lifecycle.transition.v1, got wrong-schema",
    ),
    ("transition.state", "invalid harness artifact: unknown lifecycle state flying"),
    (
        "transition.step-huge",
        "invalid harness artifact: u64 out of range for logical-step: The value 18446744073709551616 is out of range",
    ),
    (
        "transition.step-negative",
        "invalid harness artifact: u64 out of range for logical-step: The value -1 is out of range",
    ),
    ("transition.step-string", "invalid harness artifact: expected u64 for logical-step"),
    (
        "transition.supervisor-bad-ref",
        "invalid harness artifact: content ref must be blake3:<64 lowercase hex chars>, got blake3:short",
    ),
    ("transition.supervisor-bare", "invalid harness artifact: expected optional ref for supervisor"),
];

/// The golden ref of `fixture`.
pub(crate) fn golden_ref(fixture: &str) -> &'static str {
    LIFECYCLE_REFS
        .iter()
        .find(|(name, _)| *name == fixture)
        .map(|(_, reference)| *reference)
        .unwrap_or_else(|| panic!("no golden ref for {fixture}"))
}

/// The golden denial of `case`.
pub(crate) fn golden_denial(case: &str) -> &'static str {
    LIFECYCLE_DENIALS
        .iter()
        .find(|(name, _)| *name == case)
        .map(|(_, message)| *message)
        .unwrap_or_else(|| panic!("no golden denial for {case}"))
}
