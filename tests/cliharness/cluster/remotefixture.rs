use crate::suite::support::*;

pub(super) struct RecordedCliFixture {
    pub(super) _workspace: crate::test_support::ProcessWorkspace,
    pub(super) sender: std::path::PathBuf,
    pub(super) receiver: std::path::PathBuf,
    pub(super) transport: std::path::PathBuf,
    pub(super) introduction: std::path::PathBuf,
    pub(super) message: std::path::PathBuf,
    pub(super) reference: String,
}

impl RecordedCliFixture {
    pub(super) fn new() -> CliResult<Self> {
        let workspace = temp_dir("cli-recorded-remote-session")?;
        let sender = workspace.join("sender");
        let receiver = workspace.join("receiver");
        for (root, node) in [
            (&sender, "node:recorded-cli-sender"),
            (&receiver, "node:recorded-cli-receiver"),
        ] {
            let output = molten_cmd()
                .args(["node", "init", "--state-root"])
                .arg(root)
                .args(["--node-id", node, "--config-out"])
                .arg(root.with_extension("config.preserves"))
                .output()?;
            assert_success(&output, "initialize actual recorded-session node");
        }
        let transport = workspace.join("transport");
        let reference = molten::meshspace::store_content_blob(&transport, b"actual recorded CLI content")?;
        let introduction = workspace.join("introduction.preserves");
        let message = workspace.join("message.preserves");
        std::fs::write(&introduction, format!("<ready \"{reference}\">"))?;
        std::fs::write(&message, format!("<use \"état 🦀\" \"{reference}\">"))?;
        debug_assert!(!reference.is_empty());
        debug_assert!(introduction.is_file() && message.is_file());
        Ok(Self {
            _workspace: workspace,
            sender,
            receiver,
            transport,
            introduction,
            message,
            reference,
        })
    }

    pub(super) fn session(&self, operation: &str, receipt: &std::path::Path) -> std::process::Command {
        let mut command = molten_cmd();
        command
            .args(["test", "remote", "session", operation, "--sender-state-root"])
            .arg(&self.sender)
            .arg("--receiver-state-root")
            .arg(&self.receiver)
            .args(["--topic", "recorded-cli", "--receipt-out"])
            .arg(receipt);
        command
    }

    pub(super) fn source(&self, command: &mut std::process::Command, generation: u64) {
        command
            .arg("--sender-state-root")
            .arg(&self.sender)
            .arg("--receiver-state-root")
            .arg(&self.receiver)
            .arg("--session-generation")
            .arg(generation.to_string());
    }

    pub(super) fn build(
        &self,
        generation: u64,
        out: &std::path::Path,
        receipt: &std::path::Path,
    ) -> std::process::Command {
        let mut command = molten_cmd();
        command
            .args([
                "test",
                "remote",
                "envelope",
                "build",
                "--from-peer",
                "node:recorded-cli-sender",
                "--from-actor",
                "producer",
                "--to-peer",
                "node:recorded-cli-receiver",
                "--topic",
                "recorded-cli",
                "--operation",
                "message",
                "--payload",
            ])
            .arg(&self.message)
            .arg("--content-ref")
            .arg(&self.reference)
            // Neither carried list may establish receiver knowledge.
            .arg("--capability-ref")
            .arg(&self.reference)
            .arg("--evidence-ref")
            .arg(&self.reference)
            .arg("--out")
            .arg(out)
            .arg("--receipt-out")
            .arg(receipt);
        self.source(&mut command, generation);
        debug_assert!(generation > 0);
        debug_assert!(!self.reference.is_empty());
        command
    }

    pub(super) fn publish(
        &self,
        generation: u64,
        envelope: &std::path::Path,
        receipt: &std::path::Path,
    ) -> std::process::Command {
        let mut command = molten_cmd();
        command
            .args(["test", "remote", "publish-local", "--transport-root"])
            .arg(&self.transport)
            .arg("--envelope")
            .arg(envelope)
            .args(["--node", "node:recorded-cli-sender", "--receipt-out"])
            .arg(receipt);
        self.source(&mut command, generation);
        debug_assert!(generation > 0);
        debug_assert!(!self.reference.is_empty());
        command
    }
}
