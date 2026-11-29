//! A coherent forger for negative cases. It re-signs the real fixture under a test campaign key
//! after each change, so every denial below comes from the named semantic check, not from a
//! stale signature, trust ref, artifact digest or execution ref.

type ExpectedGuestExecution = super::super::ExpectedGuestExecution;
type ExperimentalTrust = super::super::ExperimentalTrust;
type GuestExecutionBundle = super::super::GuestExecutionBundle;
type GuestInputs = super::super::GuestInputs;
type ImportIssue = super::super::ImportIssue;
type ImportedGuest = super::super::ImportedGuest;

const TEST_SEED: [u8; 32] = [7; 32];

pub(super) struct Forger {
    pub inputs: GuestInputs,
    key: ed25519_dalek::SigningKey,
}

impl Forger {
    /// The real fixture, re-keyed to the test campaign key; it imports unchanged.
    pub fn new() -> Self {
        let mut forge = Self {
            inputs: super::fixture::real_inputs(),
            key: ed25519_dalek::SigningKey::from_bytes(&TEST_SEED),
        };
        let public_key = forge.public_key();
        forge.expected(|expected| expected.campaign_public_key = public_key.clone());
        forge.trust(|trust| trust.public_key = public_key);
        forge
    }

    /// `ssh-ed25519` wire blob of the test campaign key.
    fn key_blob(&self) -> Vec<u8> {
        let mut blob = super::super::sshsig::ssh_string(b"ssh-ed25519").unwrap();
        blob.extend(super::super::sshsig::ssh_string(self.key.verifying_key().as_bytes()).unwrap());
        blob
    }

    pub fn public_key(&self) -> String {
        format!("ssh-ed25519 {}", data_encoding::BASE64.encode(&self.key_blob()))
    }

    /// An armored `SSHSIG` exactly as `ssh-keygen -Y sign` writes it.
    pub fn sign(&self, message: &[u8]) -> String {
        use ed25519_dalek::Signer;
        let namespace = super::super::SIGNATURE_NAMESPACE;
        let signature = self.key.sign(&super::super::sshsig::signed_data(namespace, message).unwrap());
        let mut inner = super::super::sshsig::ssh_string(b"ssh-ed25519").unwrap();
        inner.extend(super::super::sshsig::ssh_string(&signature.to_bytes()).unwrap());
        let mut blob = b"SSHSIG".to_vec();
        blob.extend_from_slice(&1u32.to_be_bytes());
        let public = self.key_blob();
        for part in [
            public.as_slice(),
            namespace.as_bytes(),
            b"",
            b"sha512",
            inner.as_slice(),
        ] {
            blob.extend(super::super::sshsig::ssh_string(part).unwrap());
        }
        let encoded = data_encoding::BASE64.encode(&blob);
        let lines: Vec<&str> = encoded.as_bytes().chunks(70).map(|line| std::str::from_utf8(line).unwrap()).collect();
        format!("-----BEGIN SSH SIGNATURE-----\n{}\n-----END SSH SIGNATURE-----\n", lines.join("\n"))
    }

    pub fn expected(&mut self, edit: impl FnOnce(&mut ExpectedGuestExecution)) {
        let mut expected: ExpectedGuestExecution = serde_json::from_str(&self.inputs.expected).unwrap();
        edit(&mut expected);
        self.inputs.expected = serde_json::to_string_pretty(&expected).unwrap();
    }

    pub fn bundle_value(&self) -> GuestExecutionBundle {
        serde_json::from_str(&self.inputs.bundle).unwrap()
    }

    pub fn bundle(&mut self, edit: impl FnOnce(&mut GuestExecutionBundle)) {
        let mut bundle = self.bundle_value();
        edit(&mut bundle);
        self.inputs.bundle = serde_json::to_string_pretty(&bundle).unwrap();
        self.inputs.bundle_signature = self.sign(self.inputs.bundle.as_bytes());
    }

    /// Change the trust record, re-sign it, and rebind its producer ref in the bundle.
    pub fn trust(&mut self, edit: impl FnOnce(&mut ExperimentalTrust)) {
        let mut trust: ExperimentalTrust = serde_json::from_str(&self.inputs.trust).unwrap();
        edit(&mut trust);
        self.inputs.trust = serde_json::to_string_pretty(&trust).unwrap();
        self.inputs.trust_signature = self.sign(self.inputs.trust.as_bytes());
        let trust_ref = super::super::identity::producer_ref(super::super::identity::TRUST_DOMAIN, &trust).unwrap();
        self.bundle(|bundle| bundle.trust_ref = trust_ref);
    }

    /// Replace one interpreted member and rebind its declared digest, size and the execution ref.
    pub fn member(&mut self, role: &str, edit: impl FnOnce(&mut serde_json::Value)) {
        let mut value: serde_json::Value = serde_json::from_str(&self.inputs.members[role]).unwrap();
        edit(&mut value);
        let text = serde_json::to_string_pretty(&value).unwrap() + "\n";
        let digest = super::super::identity::raw_digest(text.as_bytes());
        let length = u64::try_from(text.len()).unwrap();
        self.inputs.members.insert(role.to_owned(), text);
        self.bundle(|bundle| {
            let artifact = bundle.artifacts.iter_mut().find(|artifact| artifact.role == role).unwrap();
            artifact.digest = digest;
            artifact.bytes = length;
            bundle.execution_ref = super::super::identity::execution_ref(&bundle.artifacts).unwrap();
        });
    }

    fn recompute(&self) -> super::super::chain::Recomputed {
        let expected: ExpectedGuestExecution = serde_json::from_str(&self.inputs.expected).unwrap();
        let plan = chaoscontrol_smr::admit_profile(&expected.workload).unwrap();
        let bundle = self.bundle_value();
        let sources: Vec<_> = serde_json::from_str(&self.inputs.sources).unwrap();
        let config = serde_json::from_str(&self.inputs.members["run-config"]).unwrap();
        let records: Vec<_> = serde_json::from_str(&self.inputs.members["observations"]).unwrap();
        let drains: Vec<_> = serde_json::from_str(&self.inputs.members["drains"]).unwrap();
        let retained = super::super::RetainedRun {
            bundle: &bundle,
            sources: &sources,
            config: &config,
            records: &records,
            drains: &drains,
        };
        super::super::chain::recompute(&expected, &plan, &retained).unwrap().0
    }

    /// Recompute the producer cohort and history refs over the current members, as a producer
    /// signing a coherent bundle would.
    pub fn rehistory(&mut self) {
        let recomputed = self.recompute();
        let history_ref = chaoscontrol_smr::history_report_ref(&recomputed.history).unwrap();
        self.bundle(|bundle| {
            bundle.cohort_ref = recomputed.cohort_ref;
            bundle.history_ref = history_ref;
        });
    }

    /// The outcome the signed bundle binds: its verdict and the recomputed violation keys, as
    /// ChaosControl's replay verdict writes it.
    pub fn signed_outcome(&self) -> serde_json::Value {
        let violations = self
            .recompute()
            .history
            .violations
            .into_iter()
            .map(|violation| super::super::ViolationKey {
                class: violation.class,
                replica_id: violation.replica_id,
            })
            .collect();
        let outcome = super::super::ReplayOutcome::Verdict {
            verdict: self.bundle_value().verdict,
            violations,
        };
        serde_json::to_value(outcome).unwrap()
    }

    /// The number of observation records the signed bundle binds.
    pub fn signed_observations(&self) -> u64 {
        let records: Vec<serde_json::Value> = serde_json::from_str(&self.inputs.members["observations"]).unwrap();
        u64::try_from(records.len()).unwrap()
    }

    pub fn import(&self) -> Result<ImportedGuest, ImportIssue> {
        super::super::import(&self.inputs)
    }
}
