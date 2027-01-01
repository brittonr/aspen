//! Target host architecture metadata for cross-ISA Wasm actor mobility.

/// Target host architecture for cross-ISA actor mobility metadata.
#[derive(Clone)]
#[derive(Copy)]
#[derive(Debug)]
#[derive(PartialEq)]
#[derive(Eq)]
#[derive(PartialOrd)]
#[derive(Ord)]
#[derive(Hash)]
#[derive(serde::Serialize)]
#[derive(serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
#[octet::sealed_enum]
pub enum PortableArch {
    #[serde(rename = "x86_64-linux")]
    X86_64Linux,
    #[serde(rename = "aarch64-linux")]
    Aarch64Linux,
    #[serde(rename = "aarch64-darwin")]
    Aarch64Darwin,
}

impl PortableArch {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X86_64Linux => "x86_64-linux",
            Self::Aarch64Linux => "aarch64-linux",
            Self::Aarch64Darwin => "aarch64-darwin",
        }
    }

    pub const fn tag_byte(self) -> u8 {
        match self {
            Self::X86_64Linux => 1,
            Self::Aarch64Linux => 2,
            Self::Aarch64Darwin => 3,
        }
    }

    pub fn from_tag_byte(tag: u8) -> Result<Self, super::WasmtimeHostError> {
        match tag {
            1 => Ok(Self::X86_64Linux),
            2 => Ok(Self::Aarch64Linux),
            3 => Ok(Self::Aarch64Darwin),
            other => Err(super::WasmtimeHostError::InvalidSnapshot(format!("unknown arch tag byte {other}"))),
        }
    }

    pub fn from_str_strict(value: &str) -> Result<Self, super::WasmtimeHostError> {
        match value {
            "x86_64-linux" => Ok(Self::X86_64Linux),
            "aarch64-linux" => Ok(Self::Aarch64Linux),
            "aarch64-darwin" => Ok(Self::Aarch64Darwin),
            other => Err(super::WasmtimeHostError::InvalidSnapshot(format!("unsupported arch '{other}'"))),
        }
    }

    /// Returns the compile-time architecture tag of the current host process.
    pub const fn current_host() -> Self {
        #[cfg(all(target_arch = "aarch64", target_os = "macos"))]
        {
            Self::Aarch64Darwin
        }
        #[cfg(all(target_arch = "aarch64", not(target_os = "macos")))]
        {
            Self::Aarch64Linux
        }
        #[cfg(not(target_arch = "aarch64"))]
        {
            Self::X86_64Linux
        }
    }
}

impl std::fmt::Display for PortableArch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
