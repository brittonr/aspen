#[derive(Clone, Copy)]
#[octet::sealed_enum]
pub enum Kind {
    Execution,
    AdmissionDenial,
    Replay,
}

pub struct Expected<'a> {
    pub kind: Kind,
    pub receipt: &'a str,
    /// One profile for execution/denial; segmented then uninterrupted for replay.
    pub profiles: &'a [&'a str],
}

pub struct Readback {
    identity: String,
    fixture: String,
    passed: bool,
    value: preserves::IOValue,
}

impl Readback {
    pub fn value(&self) -> &preserves::IOValue {
        &self.value
    }
    pub fn identity(&self) -> &str {
        &self.identity
    }
    // r[impl molten.spacewasm_core.nonclaims]
    pub fn render(&self) -> String {
        format!(
            "SpaceWasm fixture: {}\nProfile: {}\nStatus: {}\nReceipt: {}\n\
             Production evidence: false\nexperimental-not-release-evidence\n\
             Promotion blocker: experimental pilot; promotion requires a later accepted change",
            self.fixture,
            crate::profile::ID,
            if self.passed { "passed" } else { "blocked" },
            self.identity
        )
    }
}

/// Bounded, capability-relative canonical readback; identity/profile expectations
/// come from the operator's receipt reference, never from the submitted file.
pub fn readback(
    root: &cap_std::fs::Dir,
    relative: &std::path::Path,
    expected: Expected<'_>,
) -> Result<Readback, String> {
    if relative.as_os_str().is_empty()
        || relative.components().any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err("status path must be capability-relative without traversal".into());
    }
    const MAX_BYTES: u64 = 1_048_576;
    let file = root.open(relative).map_err(|error| error.to_string())?;
    if file.metadata().map_err(|error| error.to_string())?.len() > MAX_BYTES {
        return Err("status receipt exceeds readback bound".into());
    }
    let mut bounded = std::io::Read::take(file, MAX_BYTES + 1);
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut bounded, &mut bytes).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("status receipt exceeds readback bound".into());
    }
    let value = molten_preserves_shell::parse_canonical_bytes(&bytes).map_err(|error| error.to_string())?;
    let identity = molten_preserves_shell::canonical_hash(&value).map_err(|error| error.to_string())?;
    if identity != expected.receipt {
        return Err("status receipt identity mismatch".into());
    }
    let (fixture, passed) = validate(&value, expected.kind, expected.profiles)?;
    debug_assert_eq!(identity, expected.receipt);
    debug_assert!(bytes.len() as u64 <= MAX_BYTES);
    Ok(Readback {
        identity,
        fixture,
        passed,
        value,
    })
}

fn validate(value: &preserves::IOValue, kind: Kind, profiles: &[&str]) -> Result<(String, bool), String> {
    if matches!(kind, Kind::Replay) {
        if profiles.len() != 2 {
            return Err("replay requires both expected profiles".into());
        }
        let fields = molten_preserves_shell::simple_record_fields(value, super::REPLAY_SCHEMA, 5)
            .map_err(|error| error.to_string())?;
        if fields[3].as_boolean() != Some(false)
            || fields[4].as_string().as_deref() != Some("experimental-not-release-evidence")
        {
            return Err("production evidence overclaim".into());
        }
        molten_preserves_shell::required_content_ref_string(&fields[2], "replay receipt")
            .map_err(|error| error.to_string())?;
        let left = validate_leaf(&molten_preserves_shell::value_to_iovalue(&fields[0]), Kind::Execution, profiles[0])?;
        let right = validate_leaf(&molten_preserves_shell::value_to_iovalue(&fields[1]), Kind::Execution, profiles[1])?;
        if left.0 != right.0 {
            return Err("replay fixture identities differ".into());
        }
        debug_assert_eq!(left.0, right.0);
        debug_assert_eq!(profiles.len(), 2);
        return Ok((left.0, left.1 && right.1));
    }
    if profiles.len() != 1 {
        return Err("one expected profile required".into());
    }
    validate_leaf(value, kind, profiles[0])
}

fn validate_leaf(value: &preserves::IOValue, kind: Kind, expected_profile: &str) -> Result<(String, bool), String> {
    let (label, arity, profile_index, passed_index, production_index) = match kind {
        Kind::Execution => (super::EXECUTION_SCHEMA, 25, 5, 13, 23),
        Kind::AdmissionDenial => ("molten-spacewasm-fixture-admission-status-v1", 15, 4, 10, 13),
        Kind::Replay => return Err("invalid nested replay".into()),
    };
    let fields =
        molten_preserves_shell::simple_record_fields(value, label, arity).map_err(|error| error.to_string())?;
    if fields[0].as_string().as_deref() != Some(crate::profile::ID)
        || fields[1].as_string().as_deref() != Some(crate::profile::REVISION)
        || fields[profile_index].as_string().as_deref() != Some(expected_profile)
    {
        return Err("status profile or source cohort mismatch".into());
    }
    if fields[production_index].as_boolean() != Some(false)
        || fields[production_index.saturating_add(1)].as_string().as_deref()
            != Some("experimental-not-release-evidence")
    {
        return Err("production evidence overclaim".into());
    }
    let name =
        molten_preserves_shell::required_string_field(&fields[2], "fixture").map_err(|error| error.to_string())?;
    if !crate::fixture::NAMES.contains(&name.as_str()) {
        return Err("unknown fixture identity".into());
    }
    let is_passed = fields[passed_index].as_boolean().ok_or("status outcome must be boolean")?;
    debug_assert!(crate::fixture::NAMES.contains(&name.as_str()));
    debug_assert_eq!(fields[0].as_string().as_deref(), Some(crate::profile::ID));
    Ok((name, is_passed))
}
