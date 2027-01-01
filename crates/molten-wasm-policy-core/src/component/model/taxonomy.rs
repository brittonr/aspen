#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum EvidenceScope {
    Production,
    TestOnly,
}

impl EvidenceScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::TestOnly => "test-only",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum ArtifactKind {
    CoreModule,
    Component,
}

impl ArtifactKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CoreModule => "core-module",
            Self::Component => "component",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum RequestedExecutionProfile {
    LegacyCoreV1,
    ComponentV1,
    TimeSlicedComponentV1,
}

impl RequestedExecutionProfile {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LegacyCoreV1 => "molten.wasm.abi.v1",
            Self::ComponentV1 => "molten.wasm.component.v1",
            Self::TimeSlicedComponentV1 => "molten.wasm.component.time-sliced.v1",
        }
    }

    pub const fn required_kind(self) -> ArtifactKind {
        match self {
            Self::LegacyCoreV1 => ArtifactKind::CoreModule,
            Self::ComponentV1 | Self::TimeSlicedComponentV1 => ArtifactKind::Component,
        }
    }

    /// Whether the request asks for the time-sliced execution profile.
    pub const fn requests_time_slicing(self) -> bool {
        matches!(self, Self::TimeSlicedComponentV1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum Consumer {
    Actor,
    SystemExtension,
}

impl Consumer {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Actor => "actor",
            Self::SystemExtension => "system-extension",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum GrowthStrategy {
    Fixed,
    Dynamic,
}

impl GrowthStrategy {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fixed => "fixed",
            Self::Dynamic => "dynamic",
        }
    }
}
