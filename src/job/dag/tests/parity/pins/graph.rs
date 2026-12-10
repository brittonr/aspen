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
        "blake3:31c16b566995952ec31dfcae31da9dd5e58cb5a7867bf055e3c19227e425be79",
    ),
    (
        "selected.signature.identity-u64",
        "blake3:c97a151ce05ce133e36e2d2355a9b866759e39f2886b682e8f650cd7e89ef6b2",
    ),
    (
        "selected.signature.concat-u64",
        "blake3:ba202c0cf325ea4eafb1f8f5e063464f31367455c0399f069451742bcb89a63c",
    ),
    (
        "selected.signature.partition-even-u64",
        "blake3:ad90d6d911a3a04db27e50260883c457050321267832c5576f82e875a57c27d2",
    ),
    (
        "selected.signature.drop-u64",
        "blake3:509bd78ce873fabd62fc5a45578ed20eef97389e311058f50ef5de8a71e07ef0",
    ),
    (
        "selected.signature.sum-u64",
        "blake3:6dab6a99740017fed7d68b3996f1f58de568450736f3af44a4ea0a6163456e82",
    ),
    (
        "selected.node.source_123",
        "blake3:79f0047221d55e838f46494fe3b6ca4f1bb161a9bdb940c72184f1a7c54a033d",
    ),
    ("selected.node.ident", "blake3:04ce9522b8e65f103fda76e246de8fcd3c727dfd8745c7ff2589ab4628963d2f"),
    ("selected.node.total", "blake3:3ddac75a0aeb0ecd65a616f14184f615ac9428496abb07ed77747f6af8e36112"),
    ("selected.edge.data", "blake3:57f7f73132c37d2cfe7b06933789669334e0fad8744a40e7c87f2688f5111a90"),
    ("selected.edge.control", "blake3:8aadc52bd142867d9f2f200f4aa5d7b7ed220df278bb4b255f89f493858155c7"),
    ("selected.dag.value", "blake3:d5620a58faf31c98166bf33ae2ed6a7c88450abf3507cd42dbf3273570b98179"),
    ("selected.dag.job_ref", "blake3:d5620a58faf31c98166bf33ae2ed6a7c88450abf3507cd42dbf3273570b98179"),
    (
        "output_request.selected.default.request_ref",
        "blake3:0505b26db7443a524d377f7cfe573a1fc45563814f7b88a264773f8d52e004df",
    ),
    ("plan.selected.plan_ref", "blake3:188a0b35f93e1c60b57b500b16d67ed73c53eeb971444d1965fe7507537c3a1b"),
    ("plan.selected.receipt", "blake3:db6e3af0f8c92ecc3f663d95fe30b3d4d9e4c86dce19b3d2c8640cf56c598a34"),
    ("plan.selected.stage_order", "[gate,source,ident,total]"),
    (
        "profile.selected.profile_ref",
        "blake3:bcfcd8cce6ea38929a8cd3a7eb7dabe1b69b062682e67a13aa0392ba33fd0672",
    ),
    (
        "profile.selected.receipt",
        "blake3:4437b3961ec04ffae85c11400233e6b507dc7fc843ced0397a33fb9ad201d724",
    ),
    (
        "fusion.selected.fusion_ref",
        "blake3:89c50bba86dc21a9f7cb6e2ebad5dd1553e689994dfb7d15f988463938e8e768",
    ),
    ("fusion.selected.receipt", "blake3:e3c4c7bf49d8044e5070de44ba31315e0cbdf628fe29575cff8df84d0a7c36ad"),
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
        "blake3:0505b26db7443a524d377f7cfe573a1fc45563814f7b88a264773f8d52e004df",
    ),
    (
        "run.selected.first.stage_receipt_refs",
        concat!(
            "[",
            "blake3:e8b60d2c755bf80d2c38f8fc448e4f2a289476f968a44918c0257e8a220a35f2,",
            "blake3:18e13afab2ee69dd7d421aff0a9d8caf23a6c517ee829cfb75f67d34ab5d7c59,",
            "blake3:d1314777981b1bf54432f2277d5608e937108d08a8af8117dadf0ac1b0876224,",
            "blake3:bbd88cd0a99aa1867daaf653e860ef8bcd9a51f9638cdd5bb7654fe77124b106",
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
        "blake3:41b8112f988055fbce5de9eabfd4c07febcb5604144ec169c6be2c060b413aa0",
    ),
    (
        "run.selected.first.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
    (
        "run.selected.memo.request_ref",
        "blake3:0505b26db7443a524d377f7cfe573a1fc45563814f7b88a264773f8d52e004df",
    ),
    (
        "run.selected.memo.stage_receipt_refs",
        concat!(
            "[",
            "blake3:14d3e3d21c36c5c2e4b1de4758e6694d5b68c7cdf3d5dde8919c1125e4e8a533,",
            "blake3:95be97608917201a446452087f0a277d6d452dc8d88ca78dedeeca956fcea449,",
            "blake3:2134fa07b5dc3e6ba2576a410936de74db53ddf67d10ffbfc3d7f817c1ccd0b5,",
            "blake3:155cbe99934bfdea3e6628ff05b6472fa4876249eaaf97fe16deb31fdf5d52e1",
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
        "blake3:ca7aee1fb489a346b3ea9b70a1913be3cbc0f059577700f7a599c9a45972321c",
    ),
    (
        "run.selected.memo.output",
        "blake3:1a80edf454441da205e660770df9c52075347c94baa796eb69babaff46d4c571",
    ),
];
