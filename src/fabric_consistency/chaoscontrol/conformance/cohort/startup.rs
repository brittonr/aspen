//! Launch selection of one guest node: four explicit environment variables, or the same values
//! as `molten.guest.*` kernel command-line tokens. Never a shared run directory or signal file.

pub const GUEST_INPUT_ENV: &str = "MOLTEN_GUEST_INPUT";
pub const GUEST_ID_ENV: &str = "MOLTEN_GUEST_ID";
pub const GUEST_MODE_ENV: &str = "MOLTEN_GUEST_MODE";
pub const GUEST_DATA_ENV: &str = "MOLTEN_GUEST_DATA";
pub const GUEST_FIRST_SEQUENCE_ENV: &str = "MOLTEN_GUEST_FIRST_SEQUENCE";
pub const GUEST_CMDLINE_PREFIX: &str = "molten.guest.";
const LAUNCH_KEYS: [(&str, &str); 5] = [
    ("input", GUEST_INPUT_ENV),
    ("id", GUEST_ID_ENV),
    ("mode", GUEST_MODE_ENV),
    ("data", GUEST_DATA_ENV),
    ("first_sequence", GUEST_FIRST_SEQUENCE_ENV),
];
const MAX_CMDLINE_BYTES: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuestMode {
    /// First start over an empty data directory.
    Fresh,
    /// Restart after a ChaosControl kill over the retained data directory.
    Recover,
}

impl GuestMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Recover => "recover",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuestLaunch {
    pub input: std::path::PathBuf,
    pub guest_id: u32,
    pub mode: GuestMode,
    pub data: std::path::PathBuf,
    pub first_sequence: u64,
}

fn deny(message: &str) -> crate::failures::Failure {
    crate::failures::Failure::invalid_harness(format!("guest launch: {message}"))
}

/// The launch this process was given, `None` when it is not a guest invocation at all.
// r[impl molten.testing.chaoscontrol_smr_profile]
pub fn guest_launch(
    environment: impl Fn(&str) -> Option<String>,
    cmdline: &str,
) -> crate::failures::Result<Option<GuestLaunch>> {
    let from_environment = LAUNCH_KEYS
        .iter()
        .map(|(key, variable)| (*key, environment(variable)))
        .filter_map(|(key, value)| value.map(|value| (key, value)))
        .collect::<std::collections::BTreeMap<_, _>>();
    let from_cmdline = cmdline_tokens(cmdline)?;
    match (from_environment.is_empty(), from_cmdline.is_empty()) {
        (true, true) => Ok(None),
        (false, false) => Err(deny("environment and kernel command line both select a guest")),
        (false, true) => launch_from(&from_environment).map(Some),
        (true, false) => launch_from(&from_cmdline).map(Some),
    }
}

fn cmdline_tokens(cmdline: &str) -> crate::failures::Result<std::collections::BTreeMap<&'static str, String>> {
    if cmdline.len() > MAX_CMDLINE_BYTES {
        return Err(deny("kernel command line exceeds its byte bound"));
    }
    let mut tokens = std::collections::BTreeMap::new();
    for token in cmdline.split_ascii_whitespace() {
        let Some(rest) = token.strip_prefix(GUEST_CMDLINE_PREFIX) else {
            continue;
        };
        let (name, value) = rest.split_once('=').ok_or_else(|| deny("guest token without a value"))?;
        let key = LAUNCH_KEYS
            .iter()
            .map(|(key, _variable)| *key)
            .find(|key| *key == name)
            .ok_or_else(|| deny("unknown guest command-line token"))?;
        if tokens.insert(key, value.to_string()).is_some() {
            return Err(deny("duplicate guest command-line token"));
        }
    }
    Ok(tokens)
}

fn launch_from(values: &std::collections::BTreeMap<&str, String>) -> crate::failures::Result<GuestLaunch> {
    let value = |key: &str| values.get(key).map(String::as_str).ok_or_else(|| deny(&format!("{key} is missing")));
    let mode = match value("mode")? {
        "fresh" => GuestMode::Fresh,
        "recover" => GuestMode::Recover,
        _ => return Err(deny("mode must be fresh or recover")),
    };
    let first_sequence = value("first_sequence")?.parse::<u64>().map_err(|_| deny("first sequence is not decimal"))?;
    if first_sequence == 0 {
        return Err(deny("first sequence starts at 1"));
    }
    Ok(GuestLaunch {
        input: absolute(value("input")?)?,
        guest_id: value("id")?.parse::<u32>().map_err(|_| deny("guest id is not decimal"))?,
        mode,
        data: absolute(value("data")?)?,
        first_sequence,
    })
}

/// Runtime inputs are explicit absolute guest paths, never workspace-relative.
fn absolute(path: &str) -> crate::failures::Result<std::path::PathBuf> {
    let path = std::path::PathBuf::from(path);
    let is_normal = path
        .components()
        .all(|component| matches!(component, std::path::Component::RootDir | std::path::Component::Normal(_)));
    if !path.is_absolute() || !is_normal {
        return Err(deny("paths must be absolute and normalized"));
    }
    Ok(path)
}
