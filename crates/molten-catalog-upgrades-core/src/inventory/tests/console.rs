//! Agent console requests, routes, and calls against empty stores, pinned to the parity capture.
// r[verify molten.catalog.no_std_catalog_upgrades_and_policy_kernel]

use molten_preserves_core::build::*;
use molten_preserves_core::model::*;
use molten_preserves_core::view::*;

use crate::inventory::tests::fixtures::*;
use crate::inventory::*;
#[cfg(not(test))]
#[allow(unused_imports)]
use crate::prelude::*;

/// A tool, its arguments, and the captured request, response and receipt digests.
struct Case {
    tool: &'static str,
    args: Vec<PackedValue>,
    request: &'static str,
    response: &'static str,
    receipt: &'static str,
}

fn case(tool: &'static str, args: Vec<PackedValue>, [request, response, receipt]: [&'static str; 3]) -> Case {
    Case {
        tool,
        args,
        request,
        response,
        receipt,
    }
}

fn assert_case(case: Case) {
    let value = console::mcp_request_value(case.tool, case.args).expect("request value");
    let call = empty_call(&value);
    let observed = (canonical_hash(&value), call.response_ref.clone(), canonical_hash(&call.receipt_value));
    assert_eq!(observed, (blake(case.request), blake(case.response), blake(case.receipt)), "tool {}", case.tool);
}

fn min_length(value: PackedValue) -> Vec<PackedValue> {
    vec![arg(FieldLabel("prefix"), "0123"), record("min-length", vec![value])]
}

fn big_integer() -> PackedValue {
    PackedValue::from(u128::from(u64::MAX) + 1)
}

#[test]
fn refused_and_answered_calls_match_capture() {
    let cases = [
        case("catalog.install", args(&[("kind", "doc")]), [
            "f7a287f3645e3746db3edae6b4797b3be0afdfa7ad1d8810f78f323a3cc90753",
            "59a552cb97166d320e6610edfc47e409d569f7cdf56006628bc60daa4772ec22",
            "5654f8b731c176e2e684cb075dc1a328e55ae198fb08f31a2846945f55336488",
        ]),
        case("catalog.list", args(&[("kind", "doc")]), [
            "5f3ff08e35010c7a7a4ec4df8508f71167ed7009e3de422a676287ed170814ba",
            "5f1b5f524323c5e5ae4aac13d824377f22fc9a7e1ed984a3474fe9d459c7d4b3",
            "6d8c5f6cd59aae00518d68a65e7af49662e469090786c52933296530eaa9ab6e",
        ]),
        case("list_artifacts", Vec::new(), [
            "b97fb0aaa63532bdbcc0bee80793763a0d417a6506c4cf7d5c922d54c5ac1923",
            "626ae257164375814f7e23193d93c3bbf21c33580628bd42915ba1eea833c4ce",
            "91e0d262d8129767c2336038876cdc2dcb2ed5d3400012bb5045de9e5396dc22",
        ]),
        case("catalog.short_id", args(&[("prefix", "0123abcd")]), [
            "258d8769bd73f1cde7fadc548623ccd812baff84ef2e4ab2dc621ecf18538add",
            "d25f2ba61b5fb94b9c98a235c3b311e6c4b7fee7d4673da3855c4f2e5597dd17",
            "1768d666adc618835aeaf745cd96710883cf99cb7a08451837b010ea59e392a2",
        ]),
        case("short_id_resolve", min_length(u64_value(0)), [
            "17a572e6d9468a5aa240f5a8bb3ba454770218c974a1213b144844b7463a3a52",
            "ce749adee4cf637686d30947414fafe04eb1e27151b08dbe3edfbada9720e3d5",
            "d0d75bdae215c1a7986b2149a78b4ea5bb55aa3a8e28151c0be1e89c3701580f",
        ]),
        case("list_dependents", vec![arg(FieldLabel("reference"), &test_ref("x"))], [
            "2761bf93bcada388ecabe02ecede08cd3706948a65c634377b1f1c1e05cf4ab6",
            "103db289e86dfb8c615803f0119d6cddad6c0c6ab0d51d9521e99edd300c5757",
            "948137618e367e2ddd1bdf9a3cfb169cf7683fc814cefa55b4c21dc72fea0292",
        ]),
        case("show_receipt", vec![arg(FieldLabel("reference"), &test_ref("x"))], [
            "1fe322dc9ce0889bb40b7452e95e1b959ab944fae6c7622490a1a74c33848495",
            "d961bf5089f47f1c6014e1f97be2234cb0f2c49110e7b6a56742393c686c0f77",
            "a17f6738ff18d48885b3f01194d3f13f81e91c957b965e69df68eb87614a3799",
        ]),
    ];
    cases.into_iter().for_each(assert_case);
}

#[test]
fn search_tools_match_capture() {
    let retention_args = vec![
        arg(FieldLabel("stage"), "audit"),
        arg(FieldLabel("object-ref"), &test_ref("object")),
        arg(FieldLabel("subsystem"), "chunk-gc"),
        arg(FieldLabel("decision"), "pass"),
        arg(FieldLabel("plan-ref"), &test_ref("plan")),
        arg(FieldLabel("apply-ref"), &test_ref("apply")),
        arg(FieldLabel("execution-ref"), &test_ref("exec")),
    ];
    let cases = [
        case("search_by_schema", vec![arg(FieldLabel("schema-ref"), &test_ref("schema"))], [
            "92e2ae04490cfd174128c5978b5fe435e1d84ba22a488ce6d17a02c23aed946e",
            "9acb2ca3dd02b399ff9f84f84f6d3fdb28015fa10cc4b870007a455aa6baa3cf",
            "945739f1b30935fbfcd03d7851122b0d456fa627dcd928866c7e438a0294d7ff",
        ]),
        case("search_by_effect", vec![arg(FieldLabel("effect-ref"), &test_ref("effect"))], [
            "2047f9ab23538c037b891d046c355bc5151f48fcd8fe87d397b8775137125d72",
            "3d01ca2fff17d30febde2ab2ea5d1a2f8fe5c88137e5473ea65a66301aa845c8",
            "57dc5dd538676a3c1bff302613bf9f06f1c50f830cf1f81b93afffeea5eba676",
        ]),
        case("list_upgrade_sessions", Vec::new(), [
            "ae1c2971f4fa0ebf1022594498a8263c9782c51b95d77853a735da3045b738b1",
            "11c7cec9e3713bafe413445a2b53a5569c15a26a1815c1438adf277ff26b100c",
            "200cb0fb13eee68030bad1a363d2a1f530d37013ae527d0a9ccda4ea51ea6848",
        ]),
        case("search_transcripts", Vec::new(), [
            "0e66b7dc476115cadfc6902cd312bf0d2646e67d8047a20377dc037f13044a75",
            "0f2cf94c3ac1054c310edb7420cf4d79f19a31be201adf0d924a0e55ea30475f",
            "b36eaac375e9b0ee861cd8746be6a28134fc94b18afad6ec60b9f977519e70fa",
        ]),
        case("show_release_snapshot", args(&[("namespace", "ns"), ("snapshot-id", "s1"), ("caveat", "c")]), [
            "30073590343e4b2b3f98272a8e0aac6778b6c760980471689a63ba31133bef4a",
            "3349ee6e6bab63a52f758f280b4ebff6ffc1d3fe69c5058c9fbfe9caf271963c",
            "783af0135e52461cc4c51322b8fc6db00e003a9ca9488cf8e70e0d061fa6af8e",
        ]),
        case("list_provenance", args(&[("trust-state", "reviewed"), ("decision", "pass")]), [
            "4a22d9d8d0676bd085b6761ac1acabfb0bb4a85784554b3c21a540b6323d5891",
            "b36339cbdf62c4712d116b8cbba31401af5b22b84bfa46f284a778c25b8ecdab",
            "cdccd1bc47b6fad1d4739127921b45aed9fef79335fd0be40ae8cf49b842de10",
        ]),
        case("search_retention_gc", retention_args, [
            "c0ec7402258fc26ef6a358b9b45644e4d4e9434ea62905f6a45245b9fe451f35",
            "ea6204a75e901ca14e79ba544889ffe5eaa7b64274672c0af1e755f9af435aa1",
            "6665fb1fa62b8e516ccaaf26b47534955bd819d28608541a1d48a6276ba31615",
        ]),
        case("catalog.search", search_args(), [
            "009a6523184789db296ddd5842bc4cb04181b2af989cdf079abae3eeca9d6f2f",
            "2a2334feaa2825e647fa8909119239dd5f82859ac95776baae40f6b6ca9dba63",
            "d557ffe82883d834ff3dbd5e593428edf663ec775cc805c111a286b3faa43011",
        ]),
        case("explain_evidence", args(&[("text", "needle")]), [
            "284fe7862f9bda2638553957e1ac8ae3100301ff017bbcf1da6f8ba54ad17673",
            "594863283199af2d837eedd30f7e5b64167674fa8bda65e9531e9f4cab8c80b0",
            "bbe3aaad23e1943ae3dd1b4aa34282a9286165ea9d1e87ed2a656d2315d14b08",
        ]),
    ];
    cases.into_iter().for_each(assert_case);
}

#[test]
fn replay_search_matches_capture() {
    let pairs = [
        ("stage", "verify"),
        ("decision", "deny"),
        ("divergence", "effect-response"),
        ("actor-id", "actor:helper"),
        ("handler-profile-ref", "h"),
        ("expected-report-ref", "er"),
        ("actual-report-ref", "ar"),
        ("final-state-ref", "fs"),
        ("expected-ref", "e"),
        ("actual-ref", "a"),
        ("expected-output-ref", "eo"),
        ("actual-output-ref", "ao"),
        ("expected-effect-log-ref", "ee"),
        ("actual-effect-log-ref", "ae"),
        ("expected-final-state-ref", "efs"),
        ("actual-final-state-ref", "afs"),
        ("release-replay-verify-ref", "rv"),
        ("release-replay-index-ref", "ri"),
    ];
    assert_case(case("search_replay_evidence", args(&pairs), [
        "d7b92d8691f9f6f2c79c16c52746b5381e64adcd4686bc603cfd6ae9f6740ab4",
        "80894b1220f219a235531b2ceb3151744d30e39a28af772ebc2bda6c761f04f7",
        "115746545a407a4b3e3afa506744fbdb3b8132d1804aa37296623be27872e685",
    ]));
}

#[test]
fn failed_calls_keep_denial_diagnostics() {
    let cases = [
        case("catalog.view", Vec::new(), [
            "a591e0fe982a747d834b44f471f2f3fe7e757d18cf23c53b274795de77a3689a",
            "368424c44a9ccf889199fadc5761276708c54e5e7ac8371e17aa1b5104a44d42",
            "b0dfe8d956b852c2bf5eee88847b61905e70e7b7ce1df29a9dfb995e08fd9334",
        ]),
        case(
            "catalog.view",
            vec![
                arg(FieldLabel("reference"), &test_ref("x")),
                arg(FieldLabel("payload"), "yes"),
            ],
            [
                "6b7b21794e753783ace17d37ce339d449f7472042f84915f8e422ea2ae944a54",
                "29404e67950634e19521e50c67b4c0705016c54acc4deaae12decd39ceeb319b",
                "9f313923fc9d24ebd7b6c0d19bac73776ff8e92cf0793fe2a8fa4beec6bff68c",
            ],
        ),
        case("catalog.short_id", min_length(string("x")), [
            "f80e27f0acb6ac3ee0178b90b75eebe3c6b1921ea2bb40fe140c62554aa7f946",
            "66ddc0cbd47ec393551866709bc047067954dc45325da457a96dcb7c12b5e144",
            "aafec94b82a1d298683523db75d8647495045ab30d9384e5642dd28252008cba",
        ]),
        case("catalog.short_id", min_length(big_integer()), [
            "1632a14a06623887c6d9edf7cd72343776a8adfc7fb810f7fc88002c9d2ba644",
            "b68619b5ec82657770adc9b747453608aa9e9a04987c8f0556e889ed5121e1e4",
            "b945e92a6463cb2f6935c3a62783321da2b026774acc4b91f5af4051256b431f",
        ]),
        case("catalog.short_id", min_length(PackedValue::from(-1_i64)), [
            "dfa8a7fcefc5dc1b0868e4c3a0324a5e304759fb5919542c8714b637c8217ec6",
            "7ca185e6c36febe4091342059761c3985db7f0e67c290ef758761afdee0940b0",
            "4a03988d45fb486edc3bcd69ed35fb4b7cb4351993a72d62633fb3444d28e03f",
        ]),
        case("catalog.chunk_store", Vec::new(), [
            "1209ee91f30a812d601020e8401d8be71bd4b10c6b21de44a18e2ce8b87298e0",
            "82f0dca5a2bc6aa2066c627c1fa2949d976b0554d0e521f2b915b24d05e0a7cc",
            "2c9f61636a18dee4140749f1cbaf8ac95e7b9f01807b56fbefae6ed0783c3891",
        ]),
        case(
            "catalog.deps",
            vec![
                arg(FieldLabel("reference"), &test_ref("x")),
                arg(FieldLabel("transitive"), "yes"),
            ],
            [
                "a2712ff0cc7a7765e66c32ba34ccbd70d0f0e64249904cd7b90441a69001200d",
                "064505595f9e0ee5b12e178232be6ea7993b68d3ec79f5e131a73452fa2b1a78",
                "eca078d6f112389df69c5a3f6c560529f65db48e67bb800efe7dda606db9501a",
            ],
        ),
        case("search_by_schema", Vec::new(), [
            "b0813a1aea2a18587520e6f894a50f0b7fd5ec21c6263116abbc72f8b51debe0",
            "2ee1e50f4e1cc6499c6bd447e81f7caa6e2c352168d25bd6e5d18ad1246067c2",
            "8e5f42174427f65e58ff7881d7c5db3772e8e1b82ac3f7de33db7fbae89edf8c",
        ]),
        case("search_artifacts", args(&[("root", "nope")]), [
            "f6978ee1f7ac0b5ce939d681e2a449a1b8c43c84c155d2e819578d041c7d18d1",
            "41d98edeadc857ec33393a3afac6b991dd0d9310948b688d805d0a0000879e0b",
            "f865f36133aaa1bcd31506f2f9e180d6bf283f6075e031bf926b76271e4ff0e1",
        ]),
        case("catalog.search", vec![record("kind", vec![u64_value(3)])], [
            "464f6d5cc0f41f1c5a059523ce1c293f7f80fc9d0cad660426d5af0f90b40b77",
            "823ff88e7d778940a2a04dd3dc3155cf2d98dab0fd350b393794bde11aba1ddc",
            "91d1d5db333cd05a59f924f406ffb8ad0eb1467b912c55129238ad60152f8ede",
        ]),
    ];
    cases.into_iter().for_each(assert_case);
}

#[test]
fn receipts_and_requests_parse_and_summarize() {
    let value = console::mcp_request_value("catalog.list", args(&[("kind", "doc")])).expect("request");
    let call = empty_call(&value);
    let receipt = console::parse_mcp_receipt(&call.receipt_value).expect("receipt");
    assert_eq!(
        (receipt.tool.as_str(), receipt.catalog_receipt_ref),
        ("catalog.list", Some(blake("abaacc5033fcf0b74cfa15ad194cf9a0165041c35aa042cdad8259680547ff0f")))
    );
    assert_eq!(
        console::summary(&value).expect("request summary"),
        format!("catalog MCP request tool=catalog.list ref={}", canonical_hash(&value))
    );
    let response = console::summary(&call.response_value).expect_err("responses have no summary");
    assert_eq!(response.to_string(), "unsupported catalog MCP artifact for show");
    let request =
        console::parse_mcp_request(&console::mcp_request_value("catalog.search", search_args()).expect("search"))
            .expect("parse search");
    assert_eq!(
        (request.visibility.hidden_refs, request.visibility.redaction_profile_ref.is_some()),
        (vec![test_ref("hidden")], true)
    );
}

#[test]
fn malformed_requests_are_denied() {
    let bad = record("catalog-mcp-request-v1", ["x", "y", "z", "w"].map(string).to_vec());
    let error = console::parse_mcp_request(&bad).expect_err("bad schema");
    assert_eq!(
        error.to_string(),
        "unsupported catalog MCP request schema x; expected molten.catalog.mcp-request.v1"
    );
    assert!(console::mcp_request_value("", Vec::new()).is_err());
    let flagged = console::mcp_request_value("catalog.view", vec![record("payload", vec![true_value()])]);
    assert_eq!((console::is_read_only("catalog.view"), flagged.is_ok()), (true, true));
    assert!(!console::is_read_only("catalog.install"));
}
