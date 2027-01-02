//! Bounded Linux `/proc/<pid>/{stat,status,cgroup}` provenance inspection and cgroup v2 parsing
//! for [`super::ProcfsPeerProvenanceInspector`].

const MAX_PROC_FILE_BYTES: u64 = 8_192;

/// Inspect `/proc/<pid>/{status,stat,cgroup}` on Linux with double-checked `(uid, gid, starttime)`
/// consistency to detect PID reuse races.
///
/// # Errors
/// Returns [`super::LocalUnixError`] if `pid == 0`, procfs files are missing/malformed,
/// UID/GID do not match kernel `SO_PEERCRED`, or the process starttime changes between reads.
// r[impl molten.fabric_transport.local_unix_peercred_transport]
pub fn inspect_linux_procfs_peer_provenance(
    creds: super::PeerCredentials,
) -> Result<(String, String), super::LocalUnixError> {
    let pid = creds.pid;
    if pid == 0 {
        return Err(super::LocalUnixError::Policy(
            molten_core::fabric_transport::LocalPeerCredIssue::InvalidObservationPid,
        ));
    }
    let stat_path = std::path::PathBuf::from(format!("/proc/{pid}/stat"));
    let status_path = std::path::PathBuf::from(format!("/proc/{pid}/status"));
    let cgroup_path = std::path::PathBuf::from(format!("/proc/{pid}/cgroup"));

    let stat_before = crate::scheduler::probe::read_bounded_text(&stat_path, MAX_PROC_FILE_BYTES).ok_or_else(|| {
        super::LocalUnixError::ProcfsProvenanceUnavailable(format!("missing {}", stat_path.display()))
    })?;
    let start_before = parse_proc_stat_starttime(&stat_before).ok_or_else(|| {
        super::LocalUnixError::ProcfsProvenanceUnavailable(format!("malformed {}", stat_path.display()))
    })?;

    let status_text =
        crate::scheduler::probe::read_bounded_text(&status_path, MAX_PROC_FILE_BYTES).ok_or_else(|| {
            super::LocalUnixError::ProcfsProvenanceUnavailable(format!("missing {}", status_path.display()))
        })?;
    verify_proc_status_uid_gid(&status_text, creds)?;

    let cgroup_text =
        crate::scheduler::probe::read_bounded_text(&cgroup_path, MAX_PROC_FILE_BYTES).ok_or_else(|| {
            super::LocalUnixError::ProcfsProvenanceUnavailable(format!("missing {}", cgroup_path.display()))
        })?;
    let (cgroup_class_ref, systemd_unit_ref) = parse_cgroup_v2_and_unit(&cgroup_text)?;

    let stat_after = crate::scheduler::probe::read_bounded_text(&stat_path, MAX_PROC_FILE_BYTES).ok_or(
        super::LocalUnixError::PidReuseRaceDetected {
            pid,
            detail: "process exited during provenance inspection",
        },
    )?;
    let start_after = parse_proc_stat_starttime(&stat_after).ok_or(super::LocalUnixError::PidReuseRaceDetected {
        pid,
        detail: "malformed post-check /proc/<pid>/stat",
    })?;
    if start_before != start_after {
        return Err(super::LocalUnixError::PidReuseRaceDetected {
            pid,
            detail: "process starttime changed during provenance inspection",
        });
    }
    debug_assert!(pid > 0);
    debug_assert_eq!(start_before, start_after);

    Ok((cgroup_class_ref, systemd_unit_ref))
}

/// Parse Linux `/proc/<pid>/cgroup` (cgroup v2 `0::/<path>` or v1 fallback) into a canonical
/// `(cgroup_class_ref, systemd_unit_ref)` pair compatible with `molten-core`'s
/// `LocalPeerCredentialObservation` validation rules.
///
/// # Errors
/// Returns [`super::LocalUnixError::Policy`] if the cgroup text contains path traversal or no
/// valid hierarchy line.
pub fn parse_cgroup_v2_and_unit(cgroup_text: &str) -> Result<(String, String), super::LocalUnixError> {
    let mut selected_path: Option<&str> = None;
    for line in cgroup_text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.splitn(3, ':');
        let hierarchy = parts.next().unwrap_or_default();
        let _controllers = parts.next().unwrap_or_default();
        let Some(raw_path) = parts.next() else {
            continue;
        };
        if hierarchy == "0" {
            selected_path = Some(raw_path);
            break;
        }
        if selected_path.is_none() {
            selected_path = Some(raw_path);
        }
    }

    let raw_path = selected_path
        .ok_or(super::LocalUnixError::Policy(molten_core::fabric_transport::LocalPeerCredIssue::InvalidCgroupClass))?;
    if raw_path.contains("..") || raw_path.contains("//") {
        return Err(super::LocalUnixError::Policy(
            molten_core::fabric_transport::LocalPeerCredIssue::InvalidCgroupClass,
        ));
    }
    let normalized = raw_path.trim_matches('/');
    let cgroup_class_ref = if normalized.is_empty() {
        String::from("root.slice")
    } else {
        normalized.to_owned()
    };

    let systemd_unit_ref = extract_systemd_unit_from_cgroup(&cgroup_class_ref);
    debug_assert!(!cgroup_class_ref.is_empty());
    debug_assert!(!systemd_unit_ref.is_empty());
    Ok((cgroup_class_ref, systemd_unit_ref))
}

fn extract_systemd_unit_from_cgroup(cgroup_class_ref: &str) -> String {
    // Prefer the most specific systemd unit component (*.service, *.scope, *.slice).
    for segment in cgroup_class_ref.rsplit('/') {
        if (segment.ends_with(".service") || segment.ends_with(".scope") || segment.ends_with(".slice"))
            && is_clean_unit_token(segment)
        {
            return segment.to_owned();
        }
    }
    // Fall back to the final sanitized path segment if no standard systemd suffix exists.
    if let Some(last) = cgroup_class_ref.rsplit('/').next()
        && is_clean_unit_token(last)
    {
        return last.to_owned();
    }
    String::from("init.scope")
}

fn is_clean_unit_token(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 256
        && !segment.contains("..")
        && segment.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'@'))
}

fn parse_proc_stat_starttime(stat_text: &str) -> Option<u64> {
    // In `/proc/<pid>/stat`, field 2 (`comm`) may contain spaces/parentheses, so split after the
    // LAST `)`. Field 3 is index 0 after `)`, so field 22 (`starttime`) is index 19.
    let after_comm = stat_text.rsplit_once(") ")?.1;
    let starttime_token = after_comm.split_whitespace().nth(19)?;
    starttime_token.parse::<u64>().ok()
}

fn verify_proc_status_uid_gid(status_text: &str, creds: super::PeerCredentials) -> Result<(), super::LocalUnixError> {
    let super::PeerCredentials {
        uid: expected_uid,
        gid: expected_gid,
        pid,
    } = creds;
    let mut has_found_uid = false;
    let mut has_found_gid = false;
    for line in status_text.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            let mut cols = rest.split_whitespace();
            let real_uid = cols.next().and_then(|s| s.parse::<u32>().ok());
            let eff_uid = cols.next().and_then(|s| s.parse::<u32>().ok());
            if real_uid != Some(expected_uid) && eff_uid != Some(expected_uid) {
                return Err(super::LocalUnixError::PidReuseRaceDetected {
                    pid,
                    detail: "procfs status UID does not match SO_PEERCRED UID",
                });
            }
            has_found_uid = true;
        } else if let Some(rest) = line.strip_prefix("Gid:") {
            let mut cols = rest.split_whitespace();
            let real_gid = cols.next().and_then(|s| s.parse::<u32>().ok());
            let eff_gid = cols.next().and_then(|s| s.parse::<u32>().ok());
            if real_gid != Some(expected_gid) && eff_gid != Some(expected_gid) {
                return Err(super::LocalUnixError::PidReuseRaceDetected {
                    pid,
                    detail: "procfs status GID does not match SO_PEERCRED GID",
                });
            }
            has_found_gid = true;
        }
    }
    if !has_found_uid || !has_found_gid {
        return Err(super::LocalUnixError::ProcfsProvenanceUnavailable(format!(
            "incomplete Uid/Gid fields in /proc/{pid}/status"
        )));
    }
    debug_assert!(has_found_uid);
    debug_assert!(has_found_gid);
    Ok(())
}
