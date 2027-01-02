//! The base capture's pins for the selected-sequence, tool, envelope and run rows, as
//! `(row, value)`; list rows are `[a,b,...]`.

pub(in super::super) const CAPTURED: &[(&str, &str)] = &[
    (
        "selected.sequence_schema",
        "blake3:e6d7ac3c13248087b7a6077c8d5d3e1b5ec0b6a8f773be6080f7aa6f1b15efb0",
    ),
    ("selected.control_schema", "blake3:266d0adb0f492113b041d6eb4a98d09e1b245bc95e702324503340b9c2ce7211"),
    (
        "selected.signature.source-u64",
        "blake3:fe71d7d1f38a280ec2760aa67419c5c6d079ca20b33dabe11e7546254454a8b1",
    ),
    (
        "selected.signature.identity-u64",
        "blake3:d01d2649b6988a759a01d8b59db91310e97b52ef0e51c268083f8dcfdcd4cac7",
    ),
    (
        "selected.signature.concat-u64",
        "blake3:78af2f6900f22472a6cdb9db8fbd1de90a39cce18f4a9296f0b6f193be8e3645",
    ),
    (
        "selected.signature.partition-even-u64",
        "blake3:953c82bcc6d98f507a233ce9b86460361259b2b4491cadb60ea901a27c350b08",
    ),
    (
        "selected.signature.drop-u64",
        "blake3:95d4077c6dd90cc55851234f6abca37cf623c6818bc7d085348d69cd633804d9",
    ),
    (
        "selected.signature.sum-u64",
        "blake3:17b2f63b1664c79cb937d9aea858299b60aa7c10df197bff4e22fe77d64b0b90",
    ),
    (
        "selected.node.source_123",
        "blake3:955d1582251f9d787b7291d068bdd8067a8d895bc1a9b17ac4a60e2561c08a40",
    ),
    ("selected.node.ident", "blake3:c53b7fbcf891b3c011ea6a120557d65b01c75e6cbf8a77ac3507e4d6dc57844c"),
    ("selected.node.total", "blake3:5b3ac58da45947616e8c889bc6e42462a336bce18b3d1103e038643f0fa8e97f"),
    ("selected.edge.data", "blake3:57f7f73132c37d2cfe7b06933789669334e0fad8744a40e7c87f2688f5111a90"),
    ("selected.edge.control", "blake3:8aadc52bd142867d9f2f200f4aa5d7b7ed220df278bb4b255f89f493858155c7"),
    ("selected.dag.value", "blake3:f6b7d3806a71aab19fcf9f62ca70263b734892df3cc8e158b2b628691e691162"),
    ("selected.dag.job_ref", "blake3:f6b7d3806a71aab19fcf9f62ca70263b734892df3cc8e158b2b628691e691162"),
    (
        "output_request.selected.default.request_ref",
        "blake3:de67cc8e9f2d6c0aa1e71e9bcea3d258a27f41fcba32cfe642988ef1d7e2bdd0",
    ),
    ("plan.selected.plan_ref", "blake3:f1e72bb58cd5a86180760f8bcf32aa4c396ab38abe562fc68226b1144bfa342e"),
    ("plan.selected.receipt", "blake3:a57fadc448b715f1d6b9fee6ca67ce3547cbb8cb66164029355d3bc685ec57dc"),
    ("plan.selected.stage_order", "[gate,source,ident,total]"),
    (
        "profile.selected.profile_ref",
        "blake3:90df928cafb79e539ce2d4f0092127204728c47aab5f79c432949746f3f2079b",
    ),
    (
        "profile.selected.receipt",
        "blake3:c55261684a95403ddaf0e34af1a8bbe0aa6be048117cefe4c91c3f513c6ed900",
    ),
    (
        "fusion.selected.fusion_ref",
        "blake3:38044b511454f63fada53c77d21e504414c1d6a3a656c23260c994ef98c600cd",
    ),
    ("fusion.selected.receipt", "blake3:eb257ec598a801ed2c008548a7174d9d631ce5e9905c72390c6d2ccb2bdc3ca2"),
    ("fusion.selected.chains", "[]"),
    ("trellis.selected.order_ids", "[gate,source,ident,total]"),
    ("trellis.selected.dependency_indices", "[gate:,ident:2,source:0,total:1]"),
    ("job_tool_ref", "blake3:15bebb579f4b08d5c30a67488c548a4cc0f586aca6c5967c7849056884ed0e7f"),
    ("job_tool_version", "0.1.0"),
    (
        "worker_delivery.envelope_ref",
        "blake3:938cde7cf4af0bcd635ee76ba337bcf285876746fd57a82c11a80985b32bc903",
    ),
    (
        "worker_delivery.operation_ref",
        "blake3:4bf6af13773e43673c7898a51158fb3b0e0ee0820c8eff822b0dd10cbf4b02dd",
    ),
    (
        "run.v1.first.request_ref",
        "blake3:e90962e52c2b370a4d13015eb000e9e4453c03e1ec8b9c391c630eaa8798c703",
    ),
    (
        "run.v1.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:bce61e405bebd7c299ffe1bbe9e7a5c54513e734d2c5a6b04cde3d41d3db6aba,",
            "blake3:1701e7c1de4ea579bbc25488023ded44234fe1a52bb23ccb01f0272aaca31cf7,",
            "blake3:f026a251060091920d66b8e45f8aac29d30f6db3ad2d61fffd4598e00df472c3,",
            "blake3:667104d3223325546785ce1ea817afe389ca8bcc88c137afbb3e227eb30be19b",
            "]"
        ),
    ),
    (
        "run.v1.first.output_refs",
        "[blake3:a6290857efd4b581e4608822d7582fe735c0bf1dbeb89962716ca49a3bb47990]",
    ),
    ("run.v1.first.receipt", "blake3:6ba9be68609609f89f7d1acc142c1d8203fcf827e1da2a012be5e2b7c2f2f389"),
    ("run.v1.first.output", "blake3:2543d65828d6e1344ad8f2928de6a7c569b34500788f6015930faa3d9282b110"),
    ("run.v1.memo.request_ref", "blake3:e90962e52c2b370a4d13015eb000e9e4453c03e1ec8b9c391c630eaa8798c703"),
    (
        "run.v1.memo.stage_receipt_refs",
        concat!(
            "[",
            "blake3:5eb767db90fd1ae0153947159abb02798e76e82cb7924bc2c3858a27825ae6e7,",
            "blake3:a68ae60fdfa6de0ea814722c31c7d07a2cbd614d1fd16a57bab0b969ded3c4da,",
            "blake3:c843a89dbc40da1d752f39e18164db76433e1089b8417c8942428817472ccf3b,",
            "blake3:667104d3223325546785ce1ea817afe389ca8bcc88c137afbb3e227eb30be19b",
            "]"
        ),
    ),
    (
        "run.v1.memo.output_refs",
        "[blake3:a6290857efd4b581e4608822d7582fe735c0bf1dbeb89962716ca49a3bb47990]",
    ),
    ("run.v1.memo.receipt", "blake3:d72f1465dd5e89f8a94360f1022a00817bc9b244e1c81c2280b9f796d44c512e"),
    ("run.v1.memo.output", "blake3:2543d65828d6e1344ad8f2928de6a7c569b34500788f6015930faa3d9282b110"),
    (
        "run.sum.first.request_ref",
        "blake3:17fb3d2bafe3c636fdbe7432cb3c24878759a9a70d873e7e4a60b0349eb5ceda",
    ),
    (
        "run.sum.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:626159bf50593b69add565900b2b63cc09d8b6f3e3f46742de63b728100e7ab7,",
            "blake3:f5f980f86e585eaf16179a273dc1917dbec5d47279faf47a13889dc8ae07b266,",
            "blake3:36dff376a4abab948d3025b591e9891d7069f9e63bb34c8e5a37b1a5617065f8",
            "]"
        ),
    ),
    (
        "run.sum.first.output_refs",
        "[blake3:5fd11e160cecbb636238d4babcd525200413c8af2320098fe5ff36493727a1dc]",
    ),
    ("run.sum.first.receipt", "blake3:5f72a08a09cb92c20eb961ed9b5eaeb812eb97ac048fca697e4483f7c0653a25"),
    ("run.sum.first.output", "blake3:a2b038eb01f9e697d7fa5fd5aa981c60e9be869d37a59bd3e77316217964c940"),
    (
        "run.selected.first.request_ref",
        "blake3:de67cc8e9f2d6c0aa1e71e9bcea3d258a27f41fcba32cfe642988ef1d7e2bdd0",
    ),
    (
        "run.selected.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:a7c2c60ac45a58dc1a2205ba9fbd793ff4a559e23764369fbedf9e8739c93e69,",
            "blake3:f9480f5f66e5011782f461a2748baba784c47a9346306a3816a9e2fbe46a51c9,",
            "blake3:be9492e32daf78639c42460a93b03b0f643aa0c6e1fc15a66c7466a0dc9bb8ec,",
            "blake3:721d7d77bd837fd535511c9dc33ec111023aa5b3a1bc0d2cf559e8b8f90fe125",
            "]"
        ),
    ),
    (
        "run.selected.first.output_refs",
        concat!(
            "[",
            "blake3:dbb87b00e15864f20e6e2c28b7909da455cb9ba2a1da6a36c553ec0746536602,",
            "blake3:d3af1e4380c9e5db1e2ac84d2346628639ada057b0f9f27a4d81a5a2d572012e",
            "]"
        ),
    ),
    (
        "run.selected.first.receipt",
        "blake3:c0a173a0229e4e3a9796ec8c6ac82325fae690d74502d49f6cf7a5adb6f0dd04",
    ),
    (
        "run.selected.first.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
    (
        "run.selected.memo.request_ref",
        "blake3:de67cc8e9f2d6c0aa1e71e9bcea3d258a27f41fcba32cfe642988ef1d7e2bdd0",
    ),
    (
        "run.selected.memo.stage_receipt_refs",
        concat!(
            "[",
            "blake3:e5498df833f073d822e4630b92bfc7542b5d1e3dd34748908026d772f10aae4b,",
            "blake3:09a315c7e9aebff5731b4e7e4424a5d1263bae4a42219bd06cab39f6a1b35ce0,",
            "blake3:297ceaaddf8d72c6a15c4d8b801b70d65ea324568efba98f7406053b19eac120,",
            "blake3:47e593962823bf3788a1c996896d959b859485dbcd2c1cda88725d2a2a045142",
            "]"
        ),
    ),
    (
        "run.selected.memo.output_refs",
        concat!(
            "[",
            "blake3:dbb87b00e15864f20e6e2c28b7909da455cb9ba2a1da6a36c553ec0746536602,",
            "blake3:d3af1e4380c9e5db1e2ac84d2346628639ada057b0f9f27a4d81a5a2d572012e",
            "]"
        ),
    ),
    (
        "run.selected.memo.receipt",
        "blake3:2db15110bc3cea286944cb04d9a46a9c73b64f08b046d2f6dffd50d5b1e97ac9",
    ),
    (
        "run.selected.memo.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
];
