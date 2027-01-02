//! Candidate explanation, bundle export, disclosure profiles, redaction, and verification.

use crate::custody::*;

fn note_file(ledger: &mut super::Ledger, label: &str, file: &std::path::Path) {
    let text = std::fs::read_to_string(file).expect("read bundle file");
    ledger.note(super::EntryLabel(label), &super::text_ref(&text));
}

fn explain(root: &std::path::Path, seed: &super::flow::Seed, object_kind: Option<&str>) -> CandidateExplain {
    let is_scoped = object_kind.is_none();
    explain_candidate(CandidateExplainInput {
        root,
        object_ref: &seed.object,
        object_kind,
        retention_class: is_scoped.then_some(CLASS_DURABLE_VALUE),
        action: is_scoped.then_some(ACTION_DELETE),
        subsystem: is_scoped.then_some("ledger-gc"),
    })
    .expect("explain parity candidate")
}

fn export(
    root: &std::path::Path,
    explained: &CandidateExplain,
    out: &std::path::Path,
    disclosure: CandidateBundleExportProfile,
) -> CandidateBundle {
    export_candidate_bundle(CandidateBundleExportInput {
        root,
        explain_value: &explained.value,
        out,
        profile: disclosure,
    })
    .expect("export parity bundle")
}

fn verify(out: &std::path::Path) -> CandidateBundleVerify {
    verify_candidate_bundle(CandidateBundleVerifyInput { bundle_dir: out }).expect("verify parity bundle")
}

pub(super) fn bundles(root: &std::path::Path, seed: &super::flow::Seed, ledger: &mut super::Ledger) {
    let scoped = explain(root, seed, None);
    ledger.note(super::EntryLabel("explain"), &scoped.explain_ref);
    let diagnostic_out = root.join("bundle-diagnostic");
    let bundle = export(root, &scoped, &diagnostic_out, CandidateBundleExportProfile::Diagnostic);
    ledger.note(super::EntryLabel("bundle"), &bundle.bundle_ref);
    note_file(ledger, "diagnostic-profile", &diagnostic_out.join("bundle-profile.preserves"));
    note_file(ledger, "redacted-bundle", &diagnostic_out.join("redacted/bundle.preserves"));
    note_file(ledger, "materialization", &diagnostic_out.join("materialization-receipt.preserves"));
    ledger.note(super::EntryLabel("verify"), &verify(&diagnostic_out).verify_ref);
    let sensitive = explain(root, seed, Some("encrypted-ref"));
    ledger.note(super::EntryLabel("sensitive-explain"), &sensitive.explain_ref);
    let public_out = root.join("bundle-public");
    let public = export(root, &sensitive, &public_out, CandidateBundleExportProfile::Public);
    ledger.note(super::EntryLabel("public-bundle"), &public.bundle_ref);
    note_file(ledger, "public-profile", &public_out.join("bundle-profile.preserves"));
    let stray = public_out.join("artifacts/gc-plans/stray.preserves");
    std::fs::write(stray, "\"stray\"").expect("write stray bundle file");
    ledger.note(super::EntryLabel("tampered-verify"), &verify(&public_out).verify_ref);
    assert!(!bundle.bundle_ref.is_empty());
    assert!(!public.bundle_ref.is_empty());
}

/// Captured from the root implementation before the kernel extraction (`054b09732`).
pub(super) const EXPECTED: &[&str] = &[
    "class=blake3:8f23ff59ad02ec72999386718cf51855864a22a0b4473c321a250575ac8b2971",
    "class-summary=blake3:2880d641aee66df6e3317a9a056b14791a227c58658b14b7ba323f15f17eb54c",
    "pin=blake3:27b160bdc5f84add8a1b141f8d274dc0e3ad4694ad29854d3f3c205f57934147",
    "pin-text=blake3:d6d38bfe58dada9d693d9a071da60c0265996bbdbc6b5816ee4d8e5a15dbb56d",
    "pin-summary=blake3:f8f96ad6a9ffb875c4fe832bd1d59be455219b07516eda2a295c4f6057118ad0",
    "pin-receipt=blake3:1c55e23f90940c89a27619277821697d1b512b0262772dc8620bc1778b937eac",
    "pin-receipt-text=blake3:bcdb00edde8280d10fe9a95afde392713aa3bdb8b32f035ef70de8e22a3909b8",
    "pin-receipt-summary=blake3:1288a88e76eaef66738544acbcf1e3a11ea87995fe87554b8bcd629c777b0b20",
    "denied-receipt=blake3:28ddf5dfef16ebd9cc0d5776a8c2bdabfe7f015f184a0adb866fc87596b0970a",
    "denied-receipt-text=blake3:0eb2699d6d20a64d5c00c50868134f8c60877dd2249b4acad87d86f2b6ad207e",
    "denied-receipt-summary=blake3:fd1050dca3a8e02af617cebfc560e8cf07c24f38c0a4a866c92776dc60635043",
    "denied-index=blake3:5904006b1b1b274f14f64a083c01691ffffb28bc6c4c2126a4e326ef8de06a6d",
    "unpin-receipt=blake3:d586aca0f9850d588d6641a6a55ed67eb020d75b6de822775e5081c5b849b24d",
    "unpin-receipt-text=blake3:3138f63ac9795c17fa19aec17940487aa20c21b6131cd2e9098685db1cfd072f",
    "unpin-receipt-summary=blake3:17731ebec49f9cb4e721b954003f91a7a81c598f1f83e2f31e0ee86d6f73539f",
    "missing-unpin-receipt=blake3:43a2c377ac29358403afc12c94f5dd74546882ca717a4d00000763ebfd92a39e",
    "request=blake3:ddf4f1e0d5bf3e305e193e8cdf372e5054820579652f058c962f24c47b7c4c3c",
    "request-text=blake3:d41e07fa18a51583c2fcc6056027d6add4df2cd51fd11f6f2b8381f25e1f5bfb",
    "request-summary=blake3:2462de4ccab5bf209bb56edadd04c17c867288bb0c836b9cc91cfc547080b588",
    "response=blake3:722443e026ea61d8c83ec24e205ff7dd1fa19f95317189f339a2804204f544a2",
    "response-text=blake3:0f40974772f003a9824cd1ffc2d38597a00a4f48861d0fbfac60e816edc1b28c",
    "response-summary=blake3:a56b81030a6ee17eae126f7c9be095594f35b0de0bc595a931d1235b00ac1f81",
    "import=blake3:dcdbc74ccbc3b0371b6490c4917f1cbdde1f671f7205d644b80137fff6aaec5f",
    "import-text=blake3:1031b4faf8e739c30e80b4225006e45c3f582b1eda18a29436dd24533c64054a",
    "import-summary=blake3:3b366a4f1cd0736a33bb05104ccda182c6021fb52eff6cdb8fe134c577661f57",
    "clearance=blake3:c50e0ea1ff88da17ed490f5d63c0cf53536e7e36338aa9fa1b76f2c7617e9495",
    "clearance-text=blake3:d6d249226687e8bb59f3d89347098db1f0853d685a7702212dca9a0b0798680f",
    "clearance-summary=blake3:2caafab0fc82c7f391416a7cbc87d94d9be6dc28cf2856f9afa6acf18536e3c0",
    "tampered-import=blake3:e849d7daff909d90b875deaf030bde8bd6aac0545602df0fa729e54607b57de5",
    "tampered-import-text=blake3:dec0cbd597e1e7e1a2ed57928ba8a8cc3bf918b46a37a3425f85299bc922140d",
    "tampered-import-summary=blake3:be3ef340f951e4278342bf5155eb64565dab3a146a9dd7322ce7a5c3e4a04cfc",
    "live-workflow=blake3:7eb4bc2b3441ab6809f40d88190f2b9afd8fe16dbfc4ebef09eb1984397b66d2",
    "live-workflow-text=blake3:4ee033ee13241f2661930a14f05efdf700500153db7bce9b9b2b9d1151ec27fe",
    "live-workflow-summary=blake3:3dbb634348b04474746b9de6da2f288cab924bb35bf65f0e70b6c6155c9d37f7",
    "evidence-summary=blake3:bad92c6a7d798c28377fe196f393392d5183a0fc1cb9448693dd8cfdb4e3ca19",
    "plan=blake3:d471310815f1db7f3f34e9ede50035e839046a2a3d5a1dcea182374bbb8b323a",
    "plan-text=blake3:45e0ac4cae7bb289381672db710c7236e32f44745677b663e1e8883150f19902",
    "plan-summary=blake3:2164b5c3beef73e07466b84625bf0b51d24acad618ed4ba61d62d372fa9de92f",
    "apply=blake3:d88b34c5be649a0dd78d395d3d242c4dfe268f08393d6973667b241552eacd11",
    "apply-text=blake3:724257b5449ce4e2c55f9527efbf0507edf438629a500bd050754c855dd048e8",
    "apply-summary=blake3:cb8eebd1dd4c95aa1fedff1adfb77842b4a5acd60251725e271ec3afda31a5f7",
    "apply-receipt=blake3:c39821756ca092d009166c6867b7ef55ae9a5e34392abae8259cec0a38b61fa7",
    "apply-receipt-text=blake3:c18dfcc6239d38f83facacd250f37474c0f0d859c0ec892aa32e048faff94c7a",
    "apply-receipt-summary=blake3:23e9007dc2964cb7f14d34c9cc700f7a0220677ca6676eca7ecaf782d5554822",
    "apply-tombstone=blake3:62f516703f88477522284ed593740095e52d26cc24e42daa3eb2be2d79a07206",
    "apply-tombstone-text=blake3:528483367b6409c58c8a329c98762e5b64b7b229caca09b9ea045e64ba2e61ec",
    "apply-tombstone-summary=blake3:e011f07638191e7d8e12a16e6aed07744cf746c87d3f9aff36eff901f3926113",
    "execution=blake3:43839e8b5df0c8a17913c824ad018ebcc9e19659a64835e3a8c8ba659748b300",
    "execution-text=blake3:2d3d5b440c80cbc5133bd6181e9b4f7e9211a4a86b8d1a1ba7e307d6c0efb7c0",
    "execution-summary=blake3:d18671496ce63c34357cd77fa23baf01c6010a10052139f4ad82d3c509441b9c",
    "missing-execution=blake3:c5b93c6a4511a72d5b51d9b6f13fc2a8183888eb742203016a3879a33fe0799a",
    "missing-execution-text=blake3:282bfce6385b9372735ac8bf393735ec0e16888d9d6afbc220fbee04b6341ae1",
    "missing-execution-summary=blake3:a1326cfb3270fa9c1abbccdd0101cc0811fc45135585377a8ccbfe3640dce8d8",
    "audit=blake3:de24a8e7822208cb37ae550e3a4357b88ffd80fcd89b6fc349fac9b1426318d3",
    "audit-text=blake3:ea6ccf7c7dd114a5a4b92fa448f14ef969da856822f44d1e12a91a60389916ae",
    "audit-summary=blake3:70451db60632e04ccf8daf20964bdba80e83e6caa5a8fe5b92cb173bd601180f",
    "lifecycle=blake3:6aa35f1d78fe60e4cc44f74d07009551ff55e4c8f23685def3fe616c796e4e2c",
    "denied-plan=blake3:707e248b5b228baaada3e06a80761b47eebe2a30cb687b5a95b95403f552863f",
    "denied-plan-text=blake3:cc4f1a8ded90ba54d99dd89a6aa6c453fd6f59fa4710e14e4cadb190bdcd3c14",
    "denied-plan-summary=blake3:ce56da52f02b44b2c1cb08500ba10ae318c3f024b93ccbed82a067e4dd0d4238",
    "explain=blake3:b91fdc3beb912426ad874b04fc8b8984bdd4657cd5ca7b32749a699276155b5a",
    "bundle=blake3:d71088d7f9f4867a7b8588d4b139e89c86ade2a6a010b8fe1af89e7e1866ac9f",
    "diagnostic-profile=blake3:eb60180bfe0cca5f8013ee326d74461db5ed0b5c207614cc7b530b7eb393f729",
    "redacted-bundle=blake3:5426027835a8537fac7d8800aa89ec55a87f6bbe8f0e96da18f8e9f3f1a3b469",
    "materialization=blake3:cfcabe9c9a13816243775a2d14630bbe842630bd61bde4e2731208bb3360c4a1",
    "verify=blake3:f93f23771f7ca78ebccae25b78cfbe7bd73f4c0bd8e326323ad23d1643db0bb7",
    "sensitive-explain=blake3:445b482da02c0dce60cebbb2292477f22bfea2f38570d5a7df0291bb63cfca1e",
    "public-bundle=blake3:a2e38a4b5a7f6079b87c7da4728bc74c457b6ce0530d5d0d42367a8c76cca99b",
    "public-profile=blake3:61879f2bd45eb8b2b1d205ab2b0fa6b96c8bc95edd8c8a7a6d5400c7e174081b",
    "tampered-verify=blake3:12724abcff31bb33800897c687c712270b41e9a2360bbaeed7087143009ad4a6",
];
