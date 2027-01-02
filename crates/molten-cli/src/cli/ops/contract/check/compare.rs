pub(super) struct DiffLog {
    items: Vec<String>,
}

impl DiffLog {
    pub(super) fn new() -> Self {
        Self { items: Vec::new() }
    }

    pub(super) fn push(&mut self, entry: String) {
        self.items.push(entry);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(super) fn len(&self) -> usize {
        self.items.len()
    }

    pub(super) fn iter(&self) -> std::slice::Iter<'_, String> {
        self.items.iter()
    }
}

pub(super) fn diff_header(
    expected: &super::super::model::CommandContract,
    parsed: &super::super::model::CommandContract,
    expected_digest: &str,
    diffs: &mut DiffLog,
) -> molten::failures::Result<()> {
    if parsed.schema != expected.schema {
        diffs.push(format!("schema: expected `{}` got `{}`", expected.schema, parsed.schema));
    }
    if parsed.contract_version != expected.contract_version {
        diffs.push(format!("contract_version: expected {} got {}", expected.contract_version, parsed.contract_version));
    }
    if parsed.envelope_encoding != expected.envelope_encoding {
        diffs.push(format!(
            "envelope_encoding: expected `{}` got `{}`",
            expected.envelope_encoding, parsed.envelope_encoding
        ));
    }
    if parsed.hash_algorithm != expected.hash_algorithm {
        diffs.push(format!("hash_algorithm: expected `{}` got `{}`", expected.hash_algorithm, parsed.hash_algorithm));
    }
    if parsed.non_claims != expected.non_claims {
        diffs.push(String::from("non_claims: drifted from compiled contract"));
    }
    if molten::codec::content_ref_from_hex(&parsed.contract_blake3).is_err() {
        diffs.push(format!(
            "contract_blake3: non-canonical digest `{}` (expected 64 lowercase hex chars)",
            parsed.contract_blake3
        ));
    }
    let parsed_recomputed = super::super::model::compute_payload_digest(&parsed.payload)?;
    if parsed.contract_blake3 != parsed_recomputed {
        diffs.push(format!(
            "contract_blake3: self-digest mismatch (recorded `{}` != payload digest `{}`)",
            parsed.contract_blake3, parsed_recomputed
        ));
    }
    if parsed.contract_blake3 != expected_digest {
        diffs.push(format!("contract_blake3: expected `{}` got `{}`", expected_digest, parsed.contract_blake3));
    }
    debug_assert!(!expected_digest.is_empty());
    debug_assert!(!parsed_recomputed.is_empty());
    Ok(())
}

pub(super) fn diff_exit_codes(
    expected: &std::collections::BTreeMap<String, super::super::model::ExitCodeSpec>,
    actual: &std::collections::BTreeMap<String, super::super::model::ExitCodeSpec>,
    diffs: &mut DiffLog,
) {
    for (key, spec) in expected {
        match actual.get(key) {
            None => diffs.push(format!("exit_codes.{key}: missing in locked contract")),
            Some(found) if found != spec => {
                diffs.push(format!("exit_codes.{key}: changed (expected `{}` got `{}`)", spec.name, found.name));
            }
            Some(_) => {}
        }
    }
    for key in actual.keys() {
        if !expected.contains_key(key) {
            diffs.push(format!("exit_codes.{key}: unexpected extra exit code in locked contract"));
        }
    }
}

pub(super) fn diff_binaries(
    expected: &std::collections::BTreeMap<String, super::super::model::BinaryContract>,
    actual: &std::collections::BTreeMap<String, super::super::model::BinaryContract>,
    diffs: &mut DiffLog,
) {
    for (bin_name, exp_bin) in expected {
        let Some(act_bin) = actual.get(bin_name) else {
            diffs.push(format!("binaries.{bin_name}: missing in locked contract"));
            continue;
        };
        if exp_bin.top_level_count != act_bin.top_level_count {
            diffs.push(format!(
                "binaries.{bin_name}.top_level_count: expected {} got {}",
                exp_bin.top_level_count, act_bin.top_level_count
            ));
        }
        diff_subcommand_map(bin_name, &exp_bin.subcommands, &act_bin.subcommands, diffs);
    }
    for bin_name in actual.keys() {
        if !expected.contains_key(bin_name) {
            diffs.push(format!("binaries.{bin_name}: unexpected extra binary in locked contract"));
        }
    }
    debug_assert!(!expected.is_empty());
    debug_assert!(diffs.is_empty() || expected != actual);
}

const MAX_SUBCOMMAND_DIFF_DEPTH: usize = 64;
const MAX_SUBCOMMAND_DIFF_STACK: usize = 4_096;

#[octet::sealed_enum]
enum DiffSubcommandFrame<'a> {
    ReportMissing(String),
    InspectSubcommand {
        path: String,
        exp_cmd: &'a super::super::model::CommandSpec,
        act_cmd: &'a super::super::model::CommandSpec,
        depth: usize,
    },
    CheckRemovals {
        prefix: String,
        expected: &'a std::collections::BTreeMap<String, super::super::model::CommandSpec>,
        actual: &'a std::collections::BTreeMap<String, super::super::model::CommandSpec>,
    },
    VisitMap {
        prefix: String,
        expected: &'a std::collections::BTreeMap<String, super::super::model::CommandSpec>,
        actual: &'a std::collections::BTreeMap<String, super::super::model::CommandSpec>,
        depth: usize,
    },
}

struct MapVisit<'a> {
    prefix: String,
    expected: &'a std::collections::BTreeMap<String, super::super::model::CommandSpec>,
    actual: &'a std::collections::BTreeMap<String, super::super::model::CommandSpec>,
    depth: usize,
}

struct SubcommandDiffWalker<'a> {
    stack: Vec<DiffSubcommandFrame<'a>>,
    diffs: &'a mut DiffLog,
}

impl<'a> SubcommandDiffWalker<'a> {
    fn visit_map(&mut self, visit: MapVisit<'a>) -> bool {
        if visit.depth > MAX_SUBCOMMAND_DIFF_DEPTH {
            self.diffs.push(format!(
                "subcommand `{}`: exceeded maximum nesting depth ({MAX_SUBCOMMAND_DIFF_DEPTH})",
                visit.prefix
            ));
            return true;
        }
        if self.stack.len().saturating_add(visit.expected.len().saturating_add(1)) > MAX_SUBCOMMAND_DIFF_STACK {
            self.diffs.push(format!(
                "subcommand `{}`: exceeded diff traversal stack bound ({MAX_SUBCOMMAND_DIFF_STACK})",
                visit.prefix
            ));
            return false;
        }
        self.stack.push(DiffSubcommandFrame::CheckRemovals {
            prefix: visit.prefix.clone(),
            expected: visit.expected,
            actual: visit.actual,
        });
        for (name, exp_cmd) in visit.expected.iter().rev() {
            let path = format!("{} {name}", visit.prefix);
            if let Some(act_cmd) = visit.actual.get(name) {
                self.stack.push(DiffSubcommandFrame::InspectSubcommand {
                    path,
                    exp_cmd,
                    act_cmd,
                    depth: visit.depth,
                });
            } else {
                self.stack.push(DiffSubcommandFrame::ReportMissing(path));
            }
        }
        debug_assert!(visit.depth <= MAX_SUBCOMMAND_DIFF_DEPTH);
        debug_assert!(self.stack.len() <= MAX_SUBCOMMAND_DIFF_STACK);
        true
    }
}

fn diff_subcommand_map(
    prefix: &str,
    expected: &std::collections::BTreeMap<String, super::super::model::CommandSpec>,
    actual: &std::collections::BTreeMap<String, super::super::model::CommandSpec>,
    diffs: &mut DiffLog,
) {
    debug_assert!(!prefix.is_empty());
    let mut walker = SubcommandDiffWalker {
        stack: Vec::with_capacity(16),
        diffs,
    };
    walker.stack.push(DiffSubcommandFrame::VisitMap {
        prefix: String::from(prefix),
        expected,
        actual,
        depth: 0,
    });
    while let Some(frame) = walker.stack.pop() {
        match frame {
            DiffSubcommandFrame::ReportMissing(path) => {
                walker.diffs.push(format!("subcommand `{path}`: missing in locked contract"));
            }
            DiffSubcommandFrame::InspectSubcommand {
                path,
                exp_cmd,
                act_cmd,
                depth,
            } => {
                diff_args(&path, &exp_cmd.args, &act_cmd.args, walker.diffs);
                if walker.stack.len() >= MAX_SUBCOMMAND_DIFF_STACK {
                    walker.diffs.push(format!(
                        "subcommand `{path}`: exceeded diff traversal stack bound ({MAX_SUBCOMMAND_DIFF_STACK})"
                    ));
                    return;
                }
                walker.stack.push(DiffSubcommandFrame::VisitMap {
                    prefix: path,
                    expected: &exp_cmd.subcommands,
                    actual: &act_cmd.subcommands,
                    depth: depth.saturating_add(1),
                });
            }
            DiffSubcommandFrame::CheckRemovals {
                prefix,
                expected,
                actual,
            } => {
                for name in actual.keys() {
                    if !expected.contains_key(name) {
                        walker.diffs.push(format!("subcommand `{prefix} {name}`: removed from compiled CLI"));
                    }
                }
            }
            DiffSubcommandFrame::VisitMap {
                prefix,
                expected,
                actual,
                depth,
            } => {
                if !walker.visit_map(MapVisit {
                    prefix,
                    expected,
                    actual,
                    depth,
                }) {
                    return;
                }
            }
        }
    }
    debug_assert!(walker.stack.is_empty());
}

fn diff_args(
    cmd_path: &str,
    expected: &std::collections::BTreeMap<String, super::super::model::ArgSpec>,
    actual: &std::collections::BTreeMap<String, super::super::model::ArgSpec>,
    diffs: &mut DiffLog,
) {
    for (key, exp_arg) in expected {
        match actual.get(key) {
            None => diffs.push(format!("flag `{cmd_path} {key}`: missing in locked contract")),
            Some(act_arg) if act_arg != exp_arg => {
                diffs.push(format!(
                    "flag `{cmd_path} {key}`: specification drifted (required {}->{}, action {}->{})",
                    act_arg.is_required, exp_arg.is_required, act_arg.action, exp_arg.action
                ));
            }
            Some(_) => {}
        }
    }
    for key in actual.keys() {
        if !expected.contains_key(key) {
            diffs.push(format!("flag `{cmd_path} {key}`: removed or renamed in compiled CLI"));
        }
    }
}
