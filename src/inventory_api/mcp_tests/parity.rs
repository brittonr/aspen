//! End-to-end parity of agent calls through the shell: refs captured from the pre-extraction
//! root API at commit `493563368` for the same fixtures (base `src/parity_capture/catalog.rs`).

use super::support::*;

fn pinned(hexes: [&str; 3]) -> (String, String, String) {
    let [request, response, receipt] = hexes.map(|hex| format!("blake3:{hex}"));
    (request, response, receipt)
}

fn observed(request: &IoValue, call: &crate::inventory_api::Call) -> (String, String, String) {
    (canonical_hash(request), call.response_ref.clone(), canonical_hash(&call.receipt_value))
}

#[test]
fn empty_registry_calls_match_capture() {
    let registry = crate::inventory::tests::support::temp_dir("catalog-mcp-parity-empty");
    let big = crate::codec::parse_text("<min-length 18446744073709551616>").expect("big integer");
    let cases = [
        (request("catalog.install", vec![arg(ArgLabel("kind"), "doc")]), [
            "f7a287f3645e3746db3edae6b4797b3be0afdfa7ad1d8810f78f323a3cc90753",
            "59a552cb97166d320e6610edfc47e409d569f7cdf56006628bc60daa4772ec22",
            "5654f8b731c176e2e684cb075dc1a328e55ae198fb08f31a2846945f55336488",
        ]),
        (request("catalog.list", vec![arg(ArgLabel("kind"), "doc")]), [
            "5f3ff08e35010c7a7a4ec4df8508f71167ed7009e3de422a676287ed170814ba",
            "5f1b5f524323c5e5ae4aac13d824377f22fc9a7e1ed984a3474fe9d459c7d4b3",
            "6d8c5f6cd59aae00518d68a65e7af49662e469090786c52933296530eaa9ab6e",
        ]),
        (request("catalog.short_id", vec![arg(ArgLabel("prefix"), "0123"), big]), [
            "1632a14a06623887c6d9edf7cd72343776a8adfc7fb810f7fc88002c9d2ba644",
            "b68619b5ec82657770adc9b747453608aa9e9a04987c8f0556e889ed5121e1e4",
            "b945e92a6463cb2f6935c3a62783321da2b026774acc4b91f5af4051256b431f",
        ]),
        (request("catalog.chunk_store", Vec::new()), [
            "1209ee91f30a812d601020e8401d8be71bd4b10c6b21de44a18e2ce8b87298e0",
            "82f0dca5a2bc6aa2066c627c1fa2949d976b0554d0e521f2b915b24d05e0a7cc",
            "2c9f61636a18dee4140749f1cbaf8ac95e7b9f01807b56fbefae6ed0783c3891",
        ]),
    ];
    for (request, hexes) in cases {
        let call = super::support::call(&registry, None, &request);
        assert_eq!(observed(&request, &call), pinned(hexes));
    }
}

#[test]
fn redacted_view_and_chunk_store_calls_match_capture() {
    let root = crate::inventory::tests::support::temp_dir("catalog-mcp-parity-populated");
    let registry = root.join("registry");
    let payload = crate::inventory::tests::support::parse_text("<doc <secret \"do-not-render\">>");
    let secret = crate::inventory::tests::support::install_fixture(&registry, "doc", payload, &[], &[]);
    let include_payload = record("payload", vec![crate::codec::true_value()]);
    let view = request("catalog.view", vec![arg(ArgLabel("reference"), &secret.artifact_ref), include_payload]);
    let viewed = super::support::call(&registry, None, &view);
    assert_eq!(
        observed(&view, &viewed),
        pinned([
            "13a436c48b9d594e02aece9af790c01f9a1f1a60b776ba3880add5f04b2a8aef",
            "5013896f44253a9048bc1122bbe3775818edd93be4db61859974a56dd23ef346",
            "29ba6754a6edae4ec9cc7826b77ef16d69e84405d2009966cc9469438f5ee72f"
        ])
    );
    let chunks = root.join("chunks");
    let first = crate::blocks::put_bytes(&chunks, "artifact", b"aaaabbbb", 4).expect("put");
    crate::blocks::put_bytes(&chunks, "artifact", b"aaaacccc", 4).expect("put");
    crate::blocks::pin_manifest(&chunks, &first.manifest_ref).expect("pin manifest");
    crate::blocks::pin_chunk(&chunks, &first.chunk_refs[0]).expect("pin chunk");
    let status = request("catalog.chunk_store", Vec::new());
    let call =
        crate::inventory_api::call_with_chunk_store(&registry, None, Some(&chunks), &status).expect("chunk call");
    assert_eq!(
        observed(&status, &call),
        pinned([
            "1209ee91f30a812d601020e8401d8be71bd4b10c6b21de44a18e2ce8b87298e0",
            "7613725d405a0eadb92e5d7cd2da80337a401c4f4f6e24c713ebb6d8ec6b7a33",
            "a1e9be89e42e407fe4b32c3891b831e3652699e202b6ac64abeb7a7493e0ec51"
        ])
    );
}
