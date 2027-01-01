// r[verify molten.consensus.live_linearizability]
#[test]
fn executes_only_the_pinned_image_for_both_actions() {
    use std::os::unix::fs::PermissionsExt;

    // A shell fixture exercises execution and substitution, not register semantics.
    let script = "#!/bin/sh\nset -eu\ncase \"$1\" in\ncheck) printf '%s\\n' '{\"verdict\":\"valid\"}' > \"$3\"; if [ -f \"${3%/*}/rewrite\" ]; then printf '#!/bin/sh\\nexit 0\\n' > \"${3%/*}/checker\"; fi ;;\nvalidate) [ ! -f \"${3%/*}/rewrite\" ] ;;\n*) exit 2 ;;\nesac\n";
    let workspace = crate::test_support::process_workspace("live-checker-image").expect("owned workspace");
    let root: &std::path::Path = workspace.as_ref();
    let directory =
        cap_std::fs::Dir::open_ambient_dir(root, cap_std::ambient_authority()).expect("open work directory");
    let executable = root.join("checker");
    std::fs::write(&executable, script).expect("write checker");
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).expect("make checker executable");
    let config = super::Admitted {
        executable,
        executable_blake3: format!("blake3:{}", blake3::hash(script.as_bytes()).to_hex()),
        checker_ref: format!("blake3:{}", blake3::hash(b"reference-fixture").to_hex()),
        timeout_ms: 5_000,
        max_bytes: 1024,
    };
    let history = serde_json::json!({"input":"synthetic"});
    let files = super::Files {
        root: &directory,
        history: &history,
    };
    let checked = super::run(&config, &files).expect("execute check then validate with the original image");
    assert_eq!(checked.report(), &serde_json::json!({"verdict":"valid"}));

    directory.write("rewrite", b"").expect("enable substitution during check");
    assert_eq!(super::run(&config, &files).unwrap_err(), "checker-validate-failed");
    assert_eq!(directory.read("checker").expect("rewritten inode").as_slice(), b"#!/bin/sh\nexit 0\n");

    directory.remove_file("history.json").expect("clear work history");
    assert_eq!(super::run(&config, &files).unwrap_err(), "checker-identity");
    assert!(!directory.exists("history.json"));
}
