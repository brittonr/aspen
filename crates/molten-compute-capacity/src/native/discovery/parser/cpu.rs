pub(super) fn parse_cpu_topology(snapshot: &super::super::snapshot::HostSysfsSnapshot) -> super::super::CpuTopology {
    let architecture = super::sanitize_token(super::FallbackToken {
        raw: &snapshot.architecture,
        fallback: "unknown-linux",
    });
    let (cpuinfo_procs, cpuinfo_model, cpuinfo_flags, cpuinfo_parts, is_apple_impl) = parse_cpuinfo(&snapshot.cpuinfo);
    let sysfs_cores = snapshot.cpu_entries.iter().fold(0_u32, |acc, _| acc.saturating_add(1));
    let logical_cores = sysfs_cores.max(cpuinfo_procs).max(1);
    let physical_cores = count_physical_cores(&snapshot.cpu_entries, logical_cores);
    let dt_compat = snapshot.device_tree_compatible.as_deref().unwrap_or("");
    let is_apple_silicon = is_apple_impl || dt_compat.to_ascii_lowercase().contains("apple,");
    let model_name = resolve_cpu_model(CpuModelHints {
        cpuinfo_model: &cpuinfo_model,
        dt_compat,
        arch: &architecture,
    });
    let has_amx = detect_amx(&architecture, &cpuinfo_flags, is_apple_silicon);
    let banks = build_cpu_banks(&snapshot.cpu_entries, &cpuinfo_parts, logical_cores);
    debug_assert!(logical_cores >= 1);
    debug_assert!(!banks.is_empty());

    super::super::CpuTopology {
        architecture,
        logical_cores,
        physical_cores,
        model_name,
        banks,
        has_amx,
    }
}

const MAX_CPUINFO_PROCESSORS: usize = 4_096;

fn parse_cpuinfo(
    text: &str,
) -> (u32, String, std::collections::BTreeSet<String>, std::collections::BTreeMap<u32, String>, bool) {
    let mut processors = 0_u32;
    let mut current_proc: Option<u32> = None;
    let mut model_slice: Option<&str> = None;
    let mut flags = std::collections::BTreeSet::new();
    let mut part_entries = Vec::with_capacity(MAX_CPUINFO_PROCESSORS.min(text.lines().count()));
    let mut is_apple_impl = false;

    for line in text.lines() {
        let Some((raw_key, raw_val)) = line.split_once(':') else {
            continue;
        };
        let key = raw_key.trim();
        let val = raw_val.trim();
        match key {
            "processor" => {
                processors = processors.saturating_add(1);
                current_proc = val.parse::<u32>().ok();
            }
            "model name" | "Model" | "Hardware" if model_slice.is_none() && !val.is_empty() => {
                model_slice = Some(val);
            }
            "flags" | "Features" => {
                for tok in val.split_whitespace() {
                    flags.insert(tok.to_ascii_lowercase());
                }
            }
            "CPU implementer" if val.eq_ignore_ascii_case("0x61") => {
                is_apple_impl = true;
            }
            "CPU part" => {
                if let Some(pid) = current_proc
                    && part_entries.len() < MAX_CPUINFO_PROCESSORS
                {
                    part_entries.push((pid, val.to_ascii_lowercase()));
                }
            }
            _ => {}
        }
    }
    let model = model_slice.map(str::to_string).unwrap_or_default();
    let parts = part_entries.into_iter().collect::<std::collections::BTreeMap<_, _>>();
    debug_assert!(parts.len() <= MAX_CPUINFO_PROCESSORS);
    debug_assert_eq!(model.is_empty(), model_slice.is_none());
    (processors, model, flags, parts, is_apple_impl)
}

fn count_physical_cores(entries: &[super::super::snapshot::CpuSysfsEntry], logical_cores: u32) -> u32 {
    let mut distinct_cores = std::collections::BTreeSet::new();
    for entry in entries {
        if let Some(list) = entry.core_cpus_list.as_deref()
            && !list.is_empty()
        {
            distinct_cores.insert(list);
        }
    }
    if distinct_cores.is_empty() {
        logical_cores
    } else {
        u32::try_from(distinct_cores.len()).unwrap_or(logical_cores)
    }
}

struct CpuModelHints<'a> {
    cpuinfo_model: &'a str,
    dt_compat: &'a str,
    arch: &'a str,
}

fn resolve_cpu_model(hints: CpuModelHints<'_>) -> String {
    if !hints.cpuinfo_model.is_empty() {
        return hints.cpuinfo_model.to_string();
    }
    let dt_lower = hints.dt_compat.to_ascii_lowercase();
    if dt_lower.contains("t6022") || dt_lower.contains("m2-ultra") {
        return String::from("Apple M2 Ultra");
    }
    if dt_lower.contains("apple,") {
        return String::from("Apple Silicon");
    }
    format!("Generic {} CPU", hints.arch)
}

fn detect_amx(arch: &str, flags: &std::collections::BTreeSet<String>, is_apple_silicon: bool) -> bool {
    const AMX_FLAGS: [&str; 4] = ["amx_tile", "amx_bf16", "amx_int8", "amx"];
    if AMX_FLAGS.iter().any(|flag| flags.contains(*flag)) {
        return true;
    }
    arch.starts_with("aarch64") && is_apple_silicon
}

fn build_cpu_banks(
    entries: &[super::super::snapshot::CpuSysfsEntry],
    cpuinfo_parts: &std::collections::BTreeMap<u32, String>,
    logical_cores: u32,
) -> Vec<super::super::CpuCoreBank> {
    if entries.is_empty() {
        return vec![super::super::CpuCoreBank {
            kind: super::super::CpuCoreKind::Homogeneous,
            cluster_id: Some(0),
            cpu_ids: (0..logical_cores).collect(),
            max_freq_khz: None,
            capacity: None,
        }];
    }

    let max_cap = entries.iter().filter_map(|e| e.cpu_capacity).max();
    let min_cap = entries.iter().filter_map(|e| e.cpu_capacity).min();
    let has_asymmetric_cap = matches!((min_cap, max_cap), (Some(lo), Some(hi)) if lo < hi);

    let max_freq = entries.iter().filter_map(|e| e.max_freq_khz).max();
    let min_freq = entries.iter().filter_map(|e| e.max_freq_khz).min();
    let has_asymmetric_freq = matches!((min_freq, max_freq), (Some(lo), Some(hi)) if lo < hi);

    let hints = AsymmetricCoreHints {
        has_asymmetric_cap,
        max_cap,
        has_asymmetric_freq,
        max_freq,
    };

    let mut banks: Vec<super::super::CpuCoreBank> = Vec::with_capacity(entries.len());
    for entry in entries {
        let kind = classify_core_kind(entry, cpuinfo_parts, hints);
        let should_merge = banks.last().is_some_and(|prev| {
            prev.kind == kind
                && prev.cluster_id == entry.cluster_id
                && prev.cpu_ids.last().is_some_and(|&last_id| last_id.saturating_add(1) == entry.cpu_id)
        });
        if should_merge {
            if let Some(prev) = banks.last_mut() {
                prev.cpu_ids.push(entry.cpu_id);
            }
        } else {
            banks.push(super::super::CpuCoreBank {
                kind,
                cluster_id: entry.cluster_id,
                cpu_ids: vec![entry.cpu_id],
                max_freq_khz: entry.max_freq_khz,
                capacity: entry.cpu_capacity,
            });
        }
    }
    debug_assert!(!banks.is_empty());
    debug_assert!(banks.len() <= entries.len());
    banks
}

#[derive(Clone, Copy)]
struct AsymmetricCoreHints {
    has_asymmetric_cap: bool,
    max_cap: Option<u32>,
    has_asymmetric_freq: bool,
    max_freq: Option<u64>,
}

fn classify_core_kind(
    entry: &super::super::snapshot::CpuSysfsEntry,
    cpuinfo_parts: &std::collections::BTreeMap<u32, String>,
    hints: AsymmetricCoreHints,
) -> super::super::CpuCoreKind {
    if hints.has_asymmetric_cap
        && let (Some(cap), Some(hi)) = (entry.cpu_capacity, hints.max_cap)
    {
        debug_assert!(cap <= hi);
        debug_assert!(hints.has_asymmetric_cap);
        return if cap < hi {
            super::super::CpuCoreKind::Efficiency
        } else {
            super::super::CpuCoreKind::Performance
        };
    }
    if hints.has_asymmetric_freq
        && let (Some(freq), Some(hi)) = (entry.max_freq_khz, hints.max_freq)
    {
        return if freq < hi {
            super::super::CpuCoreKind::Efficiency
        } else {
            super::super::CpuCoreKind::Performance
        };
    }
    if let Some(part) = cpuinfo_parts.get(&entry.cpu_id) {
        if matches!(part.as_str(), "0x022" | "0x024" | "0x028" | "0x032" | "0x038" | "0x048") {
            return super::super::CpuCoreKind::Efficiency;
        }
        if matches!(part.as_str(), "0x023" | "0x025" | "0x029" | "0x033" | "0x039" | "0x049") {
            return super::super::CpuCoreKind::Performance;
        }
    }
    super::super::CpuCoreKind::Homogeneous
}
