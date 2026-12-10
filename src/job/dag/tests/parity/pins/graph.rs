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
        "blake3:884a7adab03379ec9195e6fd8737b2c15f668ee4ae6f9efe2e31cf95f516f930",
    ),
    (
        "selected.signature.identity-u64",
        "blake3:76870e3f1edfcb44ba6353c4f408e975039145902cef3597f50443c9b1ae1a88",
    ),
    (
        "selected.signature.concat-u64",
        "blake3:4b88b09cbec1202a633aed5451892fdaef4bc20bcf95989057461bd5f30024a9",
    ),
    (
        "selected.signature.partition-even-u64",
        "blake3:c6aacf2509bc97e50a63431fa766e86dffb632f68137b6c4af24061b5957870a",
    ),
    (
        "selected.signature.drop-u64",
        "blake3:4a0301599e6a8702134ef322bd35ae5d3dafbde486af29b2ed52a7aaa2fdd2ee",
    ),
    (
        "selected.signature.sum-u64",
        "blake3:bd2bf0f68e5b243dcbb0a7919260f8c7282e1a3058ddb13e330f6c0eb44b1f82",
    ),
    (
        "selected.node.source_123",
        "blake3:86b30f99094aee213d022755952e391538d3a56832389cb749f9c88303bd5e5f",
    ),
    ("selected.node.ident", "blake3:d4f6a9ecf3e325b4931d3583e6cfcb7c738471c771e8156ff1ba10b282b866ad"),
    ("selected.node.total", "blake3:0e55b7e88cd83cfa4e4befbea6eb08281d772e1127558b551bcadb5095b1aaa0"),
    ("selected.edge.data", "blake3:57f7f73132c37d2cfe7b06933789669334e0fad8744a40e7c87f2688f5111a90"),
    ("selected.edge.control", "blake3:8aadc52bd142867d9f2f200f4aa5d7b7ed220df278bb4b255f89f493858155c7"),
    ("selected.dag.value", "blake3:0d7a74fbfcd939abbeae858a2b2952bde786a7ffb778310325057e85965be85e"),
    ("selected.dag.job_ref", "blake3:0d7a74fbfcd939abbeae858a2b2952bde786a7ffb778310325057e85965be85e"),
    (
        "output_request.selected.default.request_ref",
        "blake3:44663e12495ddb9607b1704586d3d48f95bf221b17731968c021d45bbcf9f9a9",
    ),
    ("plan.selected.plan_ref", "blake3:6c5b943cbdd27fd2c84b588afa1809afce875383739ed3bd3afa8f757652c33a"),
    ("plan.selected.receipt", "blake3:e9f68bc4f1198204166202bbb021c47561142fb2165c8a8741e961876d5be444"),
    ("plan.selected.stage_order", "[gate,source,ident,total]"),
    (
        "profile.selected.profile_ref",
        "blake3:f4696d6594383e5a3af41c6e757ceaeff9ba5dce822a6a78cecddead9853b85f",
    ),
    (
        "profile.selected.receipt",
        "blake3:efd183eece4fb1fc71daaff102ba70272d2e91dcd910a774ae03839946d749a4",
    ),
    (
        "fusion.selected.fusion_ref",
        "blake3:9ceb16944c831adb2feee4911d674539ac054de89673cd8cb27d858daac15ee4",
    ),
    ("fusion.selected.receipt", "blake3:d85b27cbf67265f48c329f6c59b5c4f0e5aa46a0d1c3cb369ea7739e9cae4804"),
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
        "blake3:44663e12495ddb9607b1704586d3d48f95bf221b17731968c021d45bbcf9f9a9",
    ),
    (
        "run.selected.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:2e7f68bc81a795a6408d2fd8f7b0ce84ecd95ed3015182835f8f349b195a3b0d,",
            "blake3:cb3e25e0181d1d5e839b494707e3edc432cb7a112e109383b0879052d4ce8f94,",
            "blake3:758297c7042c08ec392a22b7a414e2678bf22690ce2f29ad200c10dbbe899a95,",
            "blake3:55c0f5cb9b31e0b0e638aed4e64bd5a2cc64da8c573d55e83c5d4b0dfee93edd",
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
        "blake3:d6f21ec89e391a213fc2a39bd5f5f3438a5eb76adca0570a2623bbec29e4807e",
    ),
    (
        "run.selected.first.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
    (
        "run.selected.memo.request_ref",
        "blake3:44663e12495ddb9607b1704586d3d48f95bf221b17731968c021d45bbcf9f9a9",
    ),
    (
        "run.selected.memo.stage_receipt_refs",
        concat!(
            "[",
            "blake3:ecb3cd411f2fe561e07e61cb13d165205d120588349b5a30c4ec2fb152df689e,",
            "blake3:a5b1029e54af10bb1244189d6a8f44b327c52623a030f6c23f3ab05949324987,",
            "blake3:a364571daaba9197c53b2b8c34b373a3d0477a8e02a39f88d7f060b20d654a78,",
            "blake3:443fd80ba365a2d1f8c7e7994f810e580d1e12039984e290a45ce3a584699818",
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
        "blake3:595f47f4f2db9664039eafb90fc7462a2b68e50666a131a075fa73eeda6643ef",
    ),
    (
        "run.selected.memo.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
];
