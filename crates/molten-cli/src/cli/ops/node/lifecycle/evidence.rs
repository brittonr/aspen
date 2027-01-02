pub(super) struct StatusOpenDenialInput<'a> {
    pub(super) out: &'a std::path::Path,
    pub(super) state_root: &'a std::path::Path,
    pub(super) target: &'a str,
    pub(super) startup_ref: &'a str,
    pub(super) config_ref: &'a str,
    pub(super) binding_ref: &'a str,
}

const PROCESS_STATUS_MAX_BYTES: u64 = 65_536;

pub(super) fn capture_process_identity() -> molten::failures::Result<molten::machine::VmProcessIdentity> {
    use std::fmt::Write;
    use std::io::Read;
    let file = std::fs::File::open("/proc/self/status").map_err(molten::failures::Failure::from)?;
    let mut status = String::new();
    file.take(PROCESS_STATUS_MAX_BYTES + 1)
        .read_to_string(&mut status)
        .map_err(molten::failures::Failure::from)?;
    if u64::try_from(status.len()).ok().is_none_or(|length| length > PROCESS_STATUS_MAX_BYTES) {
        return Err(molten::failures::Failure::invalid_harness("process status exceeds VM observation bound"));
    }
    let field = |name: &str| -> molten::failures::Result<&str> {
        status
            .lines()
            .find_map(|line| line.strip_prefix(name))
            .ok_or_else(|| molten::failures::Failure::invalid_harness(format!("process status missing {name}")))
    };
    let effective = |name: &str| -> molten::failures::Result<u32> {
        field(name)?
            .split_whitespace()
            .nth(1)
            .ok_or_else(|| {
                molten::failures::Failure::invalid_harness(format!("process status missing effective {name}"))
            })?
            .parse()
            .map_err(|_| molten::failures::Failure::invalid_harness(format!("invalid effective {name}")))
    };
    let group_text = field("Groups:")?.trim();
    let mut groups = group_text
        .split_whitespace()
        .take(molten::machine::MAX_VM_EFFECTIVE_GROUPS + 1)
        .map(|group| {
            group
                .parse::<u32>()
                .map_err(|_| molten::failures::Failure::invalid_harness("invalid process group"))
        })
        .collect::<molten::failures::Result<Vec<_>>>()?;
    if groups.len() > molten::machine::MAX_VM_EFFECTIVE_GROUPS {
        return Err(molten::failures::Failure::invalid_harness("effective group count exceeds VM bound"));
    }
    groups.sort_unstable();
    groups.dedup();
    let mut normalized_groups = String::with_capacity(group_text.len().max(1));
    for group in groups {
        if !normalized_groups.is_empty() {
            normalized_groups.push(',');
        }
        write!(&mut normalized_groups, "{group}")
            .map_err(|_| molten::failures::Failure::invalid_harness("cannot encode process groups"))?;
    }
    if normalized_groups.is_empty() {
        normalized_groups.push('-');
    }
    let cap_eff = field("CapEff:")?.trim().to_string();
    u64::from_str_radix(&cap_eff, 16)
        .map_err(|_| molten::failures::Failure::invalid_harness("invalid process capabilities"))?;
    debug_assert!(!normalized_groups.is_empty());
    debug_assert!(!cap_eff.is_empty());
    Ok(molten::machine::VmProcessIdentity {
        uid: effective("Uid:")?,
        gid: effective("Gid:")?,
        groups: normalized_groups,
        cap_eff,
    })
}

pub(super) fn capture_process_executable_ref() -> molten::failures::Result<String> {
    use std::io::Read;
    // Linux procfs pins the image executing this attempt, not a later replacement of its pathname.
    let file = std::fs::File::open("/proc/self/exe").map_err(molten::failures::Failure::from)?;
    let maximum = molten::node_state::MAX_EXECUTABLE_BYTES;
    if file.metadata().map_err(molten::failures::Failure::from)?.len() > maximum {
        return Err(molten::failures::Failure::invalid_harness("executing image exceeds observation bound"));
    }
    let mut reader = file.take(maximum.saturating_add(1));
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0u8; 16_384];
    let mut total = 0u64;
    loop {
        let bytes = reader.read(&mut buffer).map_err(molten::failures::Failure::from)?;
        if bytes == 0 {
            break;
        }
        total = total.saturating_add(
            u64::try_from(bytes).map_err(|_| molten::failures::Failure::invalid_harness("image read size overflow"))?,
        );
        if total > maximum {
            return Err(molten::failures::Failure::invalid_harness("executing image exceeds observation bound"));
        }
        hasher.update(&buffer[..bytes]);
    }
    debug_assert!(total <= maximum);
    debug_assert!(total > 0);
    Ok(format!("blake3:{}", hasher.finalize().to_hex()))
}
