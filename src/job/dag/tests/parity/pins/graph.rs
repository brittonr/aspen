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
        "blake3:bcd9a04eab4ab2bc99ca7923e13a66d45a9fe8ed1cf9012cc3ee781abbe23e40",
    ),
    (
        "selected.signature.identity-u64",
        "blake3:c6b1ce227ae97289a550e0704ec34c490074a6581d434012b3e86755fe8d4f76",
    ),
    (
        "selected.signature.concat-u64",
        "blake3:da8b1eb00f2812608e843deb8d9afb165f35c26f80c412804b5cca4e1cc629d5",
    ),
    (
        "selected.signature.partition-even-u64",
        "blake3:258ea65e4b94b5c9b17418fd4e86f30e5c1d6371e99e6b13790ee1561ef88005",
    ),
    (
        "selected.signature.drop-u64",
        "blake3:d2cb4e7afcbc02c1cd68420b053e800af9e8a59c208439055a60b1296b23738c",
    ),
    (
        "selected.signature.sum-u64",
        "blake3:5b829de2977c739e282c5d09304558238e384282c57ad70d693982865d9d1256",
    ),
    (
        "selected.node.source_123",
        "blake3:1e96f5032b9aeb978a242025c60c4d5262e56ea9a034c2ae21b3b41e0c9894f8",
    ),
    ("selected.node.ident", "blake3:f53af87b8dde5dccfba5b3d8d0ac02a24b6b1f0203dafc59bc54fabc61a5b003"),
    ("selected.node.total", "blake3:d7794d611696770ad6511d8f0d1626f8ca141bcd77f95cb3d2d8c5c586193d77"),
    ("selected.edge.data", "blake3:57f7f73132c37d2cfe7b06933789669334e0fad8744a40e7c87f2688f5111a90"),
    ("selected.edge.control", "blake3:8aadc52bd142867d9f2f200f4aa5d7b7ed220df278bb4b255f89f493858155c7"),
    ("selected.dag.value", "blake3:b9e1077c01aee425f16e1c4ae9006a40abbd992f4af512b11924d3587dd8335f"),
    ("selected.dag.job_ref", "blake3:b9e1077c01aee425f16e1c4ae9006a40abbd992f4af512b11924d3587dd8335f"),
    (
        "output_request.selected.default.request_ref",
        "blake3:e26324f370d9e2c70440e3149db3e570a6870075fd59c9b7a0ed2d82a3c395b8",
    ),
    ("plan.selected.plan_ref", "blake3:6948fb86532c3a177e173aec7dc703108af6b44855044ce65cc9ac0d60437317"),
    ("plan.selected.receipt", "blake3:eb8e1120b0de6f4e959a10e29f3b48578fcadb11bb0c6ee42e703f453a2ee928"),
    ("plan.selected.stage_order", "[gate,source,ident,total]"),
    (
        "profile.selected.profile_ref",
        "blake3:94704fbb1bb99897b694685d7dee807980e509f86f9908b6a807de81db060fec",
    ),
    (
        "profile.selected.receipt",
        "blake3:9609d92461b4474c63f0e4d22a2d298c6f1f85e478fe3833d888143d4b65ba9b",
    ),
    (
        "fusion.selected.fusion_ref",
        "blake3:bd972b1cb607227ce881e96216de4541f76a24fe3cb776d94fbffe7ede0181b7",
    ),
    ("fusion.selected.receipt", "blake3:e2ba49975123a897158e7824a0e4e28c01ceb26d42a213054606a5e60ee00978"),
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
        "blake3:e26324f370d9e2c70440e3149db3e570a6870075fd59c9b7a0ed2d82a3c395b8",
    ),
    (
        "run.selected.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:8af6b7f0a400ed8aaaec58175895dc59fb42fb0eab7b76c75d307541bbb62bee,",
            "blake3:aaab266363254a5df24b734c1549ab8d93b394fc06434065c69a28e332c19ffb,",
            "blake3:1ca182fc369c9ddb0f70789ceecaddf0c3ca16819f14b967598160e9f826a067,",
            "blake3:dea7096ac4950a6213e30a49c923a09f1b2e9b56df8b79ea40cace7763835da4",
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
        "blake3:c8c2bb21f00379f6c9fbf0ffd79216cb126e1d7c77969b8bd1c06c8b6ed80f90",
    ),
    (
        "run.selected.first.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
    (
        "run.selected.memo.request_ref",
        "blake3:e26324f370d9e2c70440e3149db3e570a6870075fd59c9b7a0ed2d82a3c395b8",
    ),
    (
        "run.selected.memo.stage_receipt_refs",
        concat!(
            "[",
            "blake3:521807a29449929fd41c8b870e8a243a4abd968dc7d9626dd848f50f8bf03133,",
            "blake3:dbe9a190d084ae412011d0adf9d34c187b05f59e2c6f3c6cf55508771e62e443,",
            "blake3:5c940fd41b2315f829e3a1f6dc5e912847932145fbe5966b05005ec906799b2a,",
            "blake3:bd5022f9799c04f5cf0f7fc4b5f2043df15e5d761e58d9d8aa31e591876e6795",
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
        "blake3:48fbad5ef128137eb1e8449fbdce8fe40890b495084dc73b70c876143e01e6be",
    ),
    (
        "run.selected.memo.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
];
