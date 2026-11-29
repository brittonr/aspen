//! The authority parity table: canonical identities the pre-extraction root implementation produced
//! for the cases `src/authority/parity/authority.rs` builds. That root test mounts this file with
//! `#[path]`, so the kernel tests and the root parity test compare against one pinned table.

pub(crate) const EXPECTED: &[(&str, &str)] = &[
    ("identity", "blake3:29e0191d3ea4f058892e9ae4cd078d99f77858f35720d5bd577ddaced3bb5631"),
    ("context", "blake3:84c50feff1cba03b1dfb01e1f7233ee7e563a021ebae7a14ec818013d9397daa"),
    ("revocation", "blake3:1fc35d40919e930d4531b579053a2ab8e9c33401ab1831542d9dcc4495f74c46"),
    ("receipt", "blake3:8d4302fdde7d0978b9c558b8e2be3688fa40c0f5f7bc096db4a2989ed0891ca5"),
    ("admission-pass", "blake3:2f37cb55f811182a9dd4c2672ac86c5334d5836e4f133cdea56855798910a22e"),
    ("admission-fail", "blake3:2c0465b0e39fa077b5bc53122a678ca02309b5f03132bba0efaf0d48e0ba0619"),
    (
        "capability-scope-admission",
        "blake3:7246f06906f7de26153a95e36f69552c9cc7d10fa5ecc431bd1e2214e567a7a8",
    ),
    ("live-ref", "blake3:2b5938fc681bfcdf1417856b8ed20d006099c3dde72751d27dd533f05415cf44"),
    ("cleanup-pass", "blake3:76ab758d5b7924f2dcb690349be39a70e3950c07de01b1dba4c1af281952a1c5"),
    ("cleanup-not-effective", "blake3:5dab5843f01ef9c332a1dc84b771963358075df1918a8d180c412c3868b6b18d"),
    ("cleanup-other-kind", "blake3:ce5135cb461f463ff50576fc880b722a1ce07ddba0ee4991a4ddaf84f325c536"),
];
