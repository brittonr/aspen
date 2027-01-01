#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum CallbackKind {
    Initialize,
    Start,
    Request,
    Message,
    StreamOpen,
    StreamEvent,
    Timer,
    Health,
    Checkpoint,
    Recover,
    Drain,
    Shutdown,
}

impl CallbackKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Initialize => "initialize",
            Self::Start => "start",
            Self::Request => "request",
            Self::Message => "message",
            Self::StreamOpen => "stream-open",
            Self::StreamEvent => "stream-event",
            Self::Timer => "timer",
            Self::Health => "health",
            Self::Checkpoint => "checkpoint",
            Self::Recover => "recover",
            Self::Drain => "drain",
            Self::Shutdown => "shutdown",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "initialize" => Some(Self::Initialize),
            "start" => Some(Self::Start),
            "request" => Some(Self::Request),
            "message" => Some(Self::Message),
            "stream-open" => Some(Self::StreamOpen),
            "stream-event" => Some(Self::StreamEvent),
            "timer" => Some(Self::Timer),
            "health" => Some(Self::Health),
            "checkpoint" => Some(Self::Checkpoint),
            "recover" => Some(Self::Recover),
            "drain" => Some(Self::Drain),
            "shutdown" => Some(Self::Shutdown),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum ExecutionProfile {
    InProcessNative,
    NativeProcess,
    SandboxedComponent,
}

impl ExecutionProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InProcessNative => "in-process-native",
            Self::NativeProcess => "native-process",
            Self::SandboxedComponent => "sandboxed-component",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[octet::sealed_enum]
pub enum SystemExtensionNonClaim {
    InstallationIsNotActivation,
    ArtifactIsNotAuthority,
    CallbackSuccessIsNotConsensus,
    CallbackSuccessIsNotDurability,
    CallbackSuccessIsNotProtocolCompatibility,
    CallbackSuccessIsNotSemanticCorrectness,
}

impl SystemExtensionNonClaim {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InstallationIsNotActivation => "installation-is-not-activation",
            Self::ArtifactIsNotAuthority => "artifact-is-not-authority",
            Self::CallbackSuccessIsNotConsensus => "callback-success-is-not-consensus-proof",
            Self::CallbackSuccessIsNotDurability => "callback-success-is-not-durability-proof",
            Self::CallbackSuccessIsNotProtocolCompatibility => "callback-success-is-not-protocol-compatibility-proof",
            Self::CallbackSuccessIsNotSemanticCorrectness => {
                "callback-success-is-not-extension-semantic-correctness-proof"
            }
        }
    }
}

const REQUIRED_NON_CLAIM_COUNT: usize = 6;

pub const REQUIRED_SYSTEM_EXTENSION_NON_CLAIMS: [SystemExtensionNonClaim; REQUIRED_NON_CLAIM_COUNT] = [
    SystemExtensionNonClaim::InstallationIsNotActivation,
    SystemExtensionNonClaim::ArtifactIsNotAuthority,
    SystemExtensionNonClaim::CallbackSuccessIsNotConsensus,
    SystemExtensionNonClaim::CallbackSuccessIsNotDurability,
    SystemExtensionNonClaim::CallbackSuccessIsNotProtocolCompatibility,
    SystemExtensionNonClaim::CallbackSuccessIsNotSemanticCorrectness,
];
