mod auth;
mod denials;
mod flow;
mod paths;
mod waiver;
mod wire;

pub(super) type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Copy)]
pub(super) struct CandidateContext<'a> {
    pub(super) state_str: &'a str,
    pub(super) candidate_gen: &'a str,
}

#[derive(Clone, Copy)]
pub(super) struct SignedContext<'a> {
    pub(super) state_str: &'a str,
    pub(super) candidate_gen: &'a str,
    pub(super) signer_pubkey: &'a str,
}

pub(super) fn molten_bin() -> &'static str {
    env!("CARGO_BIN_EXE_molten")
}

pub(super) fn gen_hex(label: &str) -> String {
    blake3::hash(label.as_bytes()).to_hex().to_string()
}

pub(super) fn utf8_str(path: &std::path::Path) -> TestResult<&str> {
    path.to_str().ok_or_else(|| "non-utf8 path".into())
}

pub(super) fn try_run_molten(args: &[&str]) -> std::io::Result<std::process::Output> {
    std::process::Command::new(molten_bin()).args(args).output()
}

pub(super) fn run_molten_json(args: &[&str], context: &str) -> TestResult<serde_json::Value> {
    let output = try_run_molten(args)?;
    assert!(output.status.success(), "{context} failed: stderr={}", String::from_utf8_lossy(&output.stderr));
    Ok(serde_json::from_slice(&output.stdout)?)
}

pub(super) fn run_molten_denied_json(args: &[&str], message: &str) -> TestResult<serde_json::Value> {
    let output = try_run_molten(args)?;
    assert!(!output.status.success(), "{message}");
    Ok(serde_json::from_slice(&output.stdout)?)
}

pub(super) fn assert_molten_denied(args: &[&str], message: &str) -> TestResult {
    let output = try_run_molten(args)?;
    assert!(!output.status.success(), "{message}");
    Ok(())
}
