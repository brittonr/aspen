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
        "blake3:907897aaaa6764e1daa09ac72c24a4034c2800a57dbd19464d5ff14a291e72aa",
    ),
    (
        "selected.signature.identity-u64",
        "blake3:790fe23370f483eed69316e9be54eaae4920f6b13f401e8128423e4db004dbce",
    ),
    (
        "selected.signature.concat-u64",
        "blake3:7cabfd1f7340a95bc0f91a96df2930344e90984e482b405b4c3dcc4736d845f5",
    ),
    (
        "selected.signature.partition-even-u64",
        "blake3:7bd215727ad1c49463d4aa251d27adbd5ea0c0e571e36988f858c4dd5391377c",
    ),
    (
        "selected.signature.drop-u64",
        "blake3:d130477334b1342354a7867fc5d2d71b256fbc430043b220e763d9d14879decb",
    ),
    (
        "selected.signature.sum-u64",
        "blake3:8ec983f9be398a48378e90399fedc7b5f9d1f6b6bc65643c87642a3c5ee64a7b",
    ),
    (
        "selected.node.source_123",
        "blake3:9982e6702dad410f5db46a3069e57bc2cfe5a766d4d09a70042223da052e494d",
    ),
    ("selected.node.ident", "blake3:8425936a21a07fccfbbb09b7ae5a9c31727d0a4185abd1474c5ec121b77aec09"),
    ("selected.node.total", "blake3:157328e6ec8a7c6864a6a7935e0f685eb09efdd75f36eadead35ce6e7f0711a9"),
    ("selected.edge.data", "blake3:57f7f73132c37d2cfe7b06933789669334e0fad8744a40e7c87f2688f5111a90"),
    ("selected.edge.control", "blake3:8aadc52bd142867d9f2f200f4aa5d7b7ed220df278bb4b255f89f493858155c7"),
    ("selected.dag.value", "blake3:46db1a2e6c9490929c8b40a6d0824ccbaa2a573968893f7ccaffb18f8cdba694"),
    ("selected.dag.job_ref", "blake3:46db1a2e6c9490929c8b40a6d0824ccbaa2a573968893f7ccaffb18f8cdba694"),
    (
        "output_request.selected.default.request_ref",
        "blake3:07a6f45a6b19423fedf925f8f8dbced40c5797468d4a8cbd52aa45e128aae212",
    ),
    ("plan.selected.plan_ref", "blake3:56b0c04eeaa621e98f8277417ff51ab86f42931b86b40c5af97f29d9cb6d12c3"),
    ("plan.selected.receipt", "blake3:1958922774a25a413a39f9bac5cff314b1fcd3c62cad5a78fee229cedf808f69"),
    ("plan.selected.stage_order", "[gate,source,ident,total]"),
    (
        "profile.selected.profile_ref",
        "blake3:2b6fd2b99a24c11e26780ffc2c30bfe687a1895553f5adcd02282883d6cab848",
    ),
    (
        "profile.selected.receipt",
        "blake3:6734cf27d055a365896ba24bee58e8535c731daeae718120b4753105520cf855",
    ),
    (
        "fusion.selected.fusion_ref",
        "blake3:d41b71083c7771d696b711c323763ac5fc4fc7412e478cf147cad3b12a6fa4bc",
    ),
    ("fusion.selected.receipt", "blake3:fcc0f35a4ce074a988c94dacac2941ec47691a522ff0e77e7a0fff8b2a8a9393"),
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
        "blake3:07a6f45a6b19423fedf925f8f8dbced40c5797468d4a8cbd52aa45e128aae212",
    ),
    (
        "run.selected.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:f50f53d985e96cae95bf7143fde95b5b97a58e357169effe15958e51cb6eed40,",
            "blake3:f06aa986919ea7e71f28bc64221bc84aad14e5636516a0ededee3bc71bdcf782,",
            "blake3:e6ce0769c83a32e5fcf7cac7e05c67343aed2aa41c018b92a55357d33733d30a,",
            "blake3:41d3ba0874c7de8fb5c944d6cef6cd4874befb086cc5a5b29cc85832b86aef8f",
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
        "blake3:602bae78e0f7870bc2089df136d87f2c7fff244e4bfb14e399f8ec42a4c7dafb",
    ),
    (
        "run.selected.first.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
    (
        "run.selected.memo.request_ref",
        "blake3:07a6f45a6b19423fedf925f8f8dbced40c5797468d4a8cbd52aa45e128aae212",
    ),
    (
        "run.selected.memo.stage_receipt_refs",
        concat!(
            "[",
            "blake3:4dcc226c91570fa5b44de080191e6726006b5de80dc68d20312125dd9e6d7eb3,",
            "blake3:997b1fb64f55858f78408f4b1e1ec3a9ef9b7dd9f79bbbe31fab0e72fe8eadc0,",
            "blake3:2082b8f7a542c024ed4d01857ad922274d6c16fbf02fbd1a5881deb524c8c077,",
            "blake3:9f984bd4ca89c264d59c6c21858b049358a520bee827de59664075fa78d44000",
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
        "blake3:b1e6edaf2870e0dd1740cb8f7927a96b0a767981d459b12f1894d12cc961e457",
    ),
    (
        "run.selected.memo.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
];
