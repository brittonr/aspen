fn main() {
    println!("cargo:rustc-check-cfg=cfg(molten_nightly)");
    println!("cargo:rerun-if-env-changed=RUSTC");
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| std::ffi::OsString::from("rustc"));
    let is_nightly = std::process::Command::new(rustc)
        .arg("--version")
        .output()
        .ok()
        .and_then(|output| String::from_utf8(output.stdout).ok())
        .is_some_and(|version| version.contains("nightly"));
    if is_nightly {
        println!("cargo:rustc-cfg=molten_nightly");
    }
}
