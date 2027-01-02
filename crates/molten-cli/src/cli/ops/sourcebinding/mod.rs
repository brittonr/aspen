//! `molten source-binding`: approval-host commands over a signed source binding pair.

#[derive(Debug, clap::Subcommand)]
#[octet::sealed_enum]
pub(crate) enum Command {
    /// Verify a build attestation against its runtime binding on the approval host. Both outputs
    /// must be signed by the selected key; nodes never run this.
    VerifyAttestation(VerifyAttestation),
}

#[derive(Debug, clap::Args)]
pub(crate) struct VerifyAttestation {
    /// Absolute path of the Nix executable that verifies signatures and NAR identities.
    #[arg(long)]
    nix: std::path::PathBuf,
    /// The source signer's full public key (`name:base64`).
    #[arg(long)]
    public_key: String,
    /// The runtime output (`out`) that nodes admit.
    #[arg(long)]
    runtime: std::path::PathBuf,
    /// The build attestation output, kept on the build or approval host.
    #[arg(long)]
    attestation: std::path::PathBuf,
    /// Also rebuild the candidate derivation and require bit-identical outputs.
    #[arg(long)]
    rebuild: bool,
    /// Where to write the canonical verification record; the file must not exist.
    #[arg(long)]
    out: std::path::PathBuf,
}

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        Command::VerifyAttestation(input) => verify_attestation(input),
    }
}

fn verify_attestation(input: VerifyAttestation) -> molten::failures::Result<()> {
    let verified = molten::daemon_core::verify_source_evidence(&molten::daemon_core::VerificationInput {
        nix: input.nix,
        public_key: input.public_key,
        runtime: input.runtime,
        attestation: input.attestation,
        rebuild: input.rebuild,
    })?;
    let bytes = molten::codec::canonical_bytes(&verified.verification_value)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&input.out)
        .map_err(molten::failures::Failure::from)?;
    std::io::Write::write_all(&mut file, &bytes).map_err(molten::failures::Failure::from)?;
    println!(
        "source attestation verified binding_ref={} provenance_ref={} verification_ref={}",
        verified.binding_ref, verified.provenance_ref, verified.verification_ref
    );
    debug_assert!(!bytes.is_empty());
    debug_assert!(input.out.exists());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[derive(clap::Parser)]
    struct Harness {
        #[command(subcommand)]
        command: super::Command,
    }

    fn parse(arguments: &[&str]) -> Result<super::Command, clap::Error> {
        let mut argv = vec!["source-binding"];
        argv.extend_from_slice(arguments);
        <Harness as clap::Parser>::try_parse_from(argv).map(|harness| harness.command)
    }

    struct AttestArgs<'a> {
        nix: &'a str,
        runtime: &'a str,
        out: &'a str,
    }

    fn arguments<'a>(spec: AttestArgs<'a>) -> Vec<&'a str> {
        vec![
            "verify-attestation",
            "--nix",
            spec.nix,
            "--public-key",
            "operator:key",
            "--runtime",
            spec.runtime,
            "--attestation",
            "/nix/store/rrrrrrrrrrrrrrrrrrrrrrrrrrrrrrrr-molten-node-source-binding-v2-attestation",
            "--rebuild",
            "--out",
            spec.out,
        ]
    }

    // r[verify molten.startup_binding.attestation_verification]
    #[test]
    fn verify_attestation_requires_both_outputs_and_writes_nothing_when_denied() {
        let workspace = crate::test_support::process_workspace("source-binding-command").expect("isolated workspace");
        let out = workspace.join("verification.preserves");
        let out = out.to_str().expect("UTF-8 path");
        let runtime = workspace.join("runtime");
        std::fs::create_dir(&runtime).expect("non-store runtime directory");
        let runtime = runtime.to_str().expect("UTF-8 path");
        let command = parse(&arguments(AttestArgs {
            nix: "/run/current-system/sw/bin/nix",
            runtime,
            out,
        }))
        .expect("command parses");
        let denial = format!("{:?}", super::run(command).expect_err("a non-store runtime output is refused"));
        assert!(denial.contains("exact immutable store output"), "{denial}");
        let relative = parse(&arguments(AttestArgs {
            nix: "nix",
            runtime,
            out,
        }))
        .expect("command parses");
        let denial = format!("{:?}", super::run(relative).expect_err("an ambient verifier is refused"));
        assert!(denial.contains("absolute Nix executable"), "{denial}");
        assert!(!std::path::Path::new(out).exists(), "a denied verification writes no record");
        let mut missing = arguments(AttestArgs {
            nix: "/run/current-system/sw/bin/nix",
            runtime,
            out,
        });
        missing.retain(|argument| !argument.ends_with("-attestation") && *argument != "--attestation");
        assert!(parse(&missing).is_err(), "the attestation output is required");
    }
}
