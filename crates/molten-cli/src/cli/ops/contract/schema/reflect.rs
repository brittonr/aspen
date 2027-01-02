const MAX_CONTRACT_SUBCOMMANDS: usize = 256;
const MAX_CONTRACT_ARGS: usize = 256;
const MAX_CONTRACT_COMMAND_DEPTH: usize = 32;
const MAX_CONTRACT_TOTAL_COMMANDS: usize = 4_096;

fn introspect_named_subcommand(sub: &clap::Command) -> molten::failures::Result<(String, super::CommandSpec)> {
    Ok((String::from(sub.get_name()), introspect_command(sub)?))
}

pub(super) fn introspect_binary(
    binary: &str,
    command: &clap::Command,
    excluded_top: &[&str],
) -> molten::failures::Result<super::BinaryContract> {
    let mut subcommands = std::collections::BTreeMap::new();
    for sub in command.get_subcommands() {
        let name = sub.get_name();
        if name == "help" || sub.is_hide_set() || excluded_top.contains(&name) {
            continue;
        }
        if subcommands.len() >= MAX_CONTRACT_SUBCOMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "binary `{binary}` exceeds {MAX_CONTRACT_SUBCOMMANDS} top-level subcommands bound"
            )));
        }
        let (sub_name, spec) = introspect_named_subcommand(sub)?;
        subcommands.insert(sub_name, spec);
    }
    debug_assert!(!binary.is_empty());
    debug_assert!(subcommands.len() <= MAX_CONTRACT_SUBCOMMANDS);
    Ok(super::BinaryContract {
        binary: String::from(binary),
        top_level_count: subcommands.len(),
        subcommands,
    })
}

#[octet::sealed_enum]
enum IntrospectFrame<'a> {
    Enter {
        command: &'a clap::Command,
        depth: usize,
    },
    Finish {
        name: String,
        args: std::collections::BTreeMap<String, super::ArgSpec>,
        child_count: usize,
    },
}

fn introspect_single_arg(arg: &clap::Arg) -> molten::failures::Result<(String, super::ArgSpec)> {
    let id = arg.get_id().as_str();
    let key = if let Some(long) = arg.get_long() {
        format!("--{long}")
    } else if let Some(short) = arg.get_short() {
        format!("-{short}")
    } else {
        format!("<{id}>")
    };
    let mut aliases: Vec<String> = arg.get_visible_aliases().into_iter().flatten().map(String::from).collect();
    aliases.sort();
    aliases.dedup();
    let default_values: Vec<String> =
        arg.get_default_values().iter().map(|value| value.to_string_lossy().into_owned()).collect();
    let possible_values: Vec<String> = arg
        .get_possible_values()
        .into_iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| String::from(value.get_name()))
        .collect();
    let action = String::from(arg_action_name(arg.get_action())?);
    debug_assert!(!id.is_empty());
    debug_assert!(!key.is_empty());
    Ok((key, super::ArgSpec {
        id: String::from(id),
        long: arg.get_long().map(String::from),
        short: arg.get_short().map(|ch| ch.to_string()),
        aliases,
        is_positional: arg.is_positional(),
        is_required: arg.is_required_set(),
        action,
        default_values,
        possible_values,
    }))
}

fn introspect_command_args(
    command: &clap::Command,
) -> molten::failures::Result<std::collections::BTreeMap<String, super::ArgSpec>> {
    let mut args = std::collections::BTreeMap::new();
    for arg in command.get_arguments() {
        let id = arg.get_id().as_str();
        if id == "help" || id == "version" || arg.is_hide_set() {
            continue;
        }
        if args.len() >= MAX_CONTRACT_ARGS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command `{}` exceeds {MAX_CONTRACT_ARGS} arguments bound",
                command.get_name()
            )));
        }
        let (key, spec) = introspect_single_arg(arg)?;
        args.insert(key, spec);
    }
    Ok(args)
}

struct CommandIntrospector<'a> {
    stack: Vec<IntrospectFrame<'a>>,
    completed: Vec<super::CommandSpec>,
    visited_commands: usize,
}

impl<'a> CommandIntrospector<'a> {
    fn enter(&mut self, command: &'a clap::Command, depth: usize) -> molten::failures::Result<()> {
        if depth > MAX_CONTRACT_COMMAND_DEPTH {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command `{}` exceeds {MAX_CONTRACT_COMMAND_DEPTH} nesting depth bound",
                command.get_name()
            )));
        }
        self.visited_commands = self.visited_commands.saturating_add(1);
        if self.visited_commands > MAX_CONTRACT_TOTAL_COMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command tree exceeds {MAX_CONTRACT_TOTAL_COMMANDS} total commands bound"
            )));
        }
        let args = introspect_command_args(command)?;
        let mut visible_subs: Vec<&clap::Command> = Vec::new();
        for sub in command.get_subcommands() {
            let name = sub.get_name();
            if name == "help" || sub.is_hide_set() {
                continue;
            }
            if visible_subs.len() >= MAX_CONTRACT_SUBCOMMANDS {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "command `{}` exceeds {MAX_CONTRACT_SUBCOMMANDS} subcommands bound",
                    command.get_name()
                )));
            }
            visible_subs.push(sub);
        }
        let needed = visible_subs.len().saturating_add(1);
        if self.stack.len().saturating_add(needed) > MAX_CONTRACT_TOTAL_COMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command tree exceeds {MAX_CONTRACT_TOTAL_COMMANDS} total commands bound"
            )));
        }
        self.stack.push(IntrospectFrame::Finish {
            name: String::from(command.get_name()),
            args,
            child_count: visible_subs.len(),
        });
        for sub in visible_subs.into_iter().rev() {
            self.stack.push(IntrospectFrame::Enter {
                command: sub,
                depth: depth.saturating_add(1),
            });
        }
        debug_assert!(depth <= MAX_CONTRACT_COMMAND_DEPTH);
        debug_assert!(self.visited_commands <= MAX_CONTRACT_TOTAL_COMMANDS);
        Ok(())
    }

    fn finish(
        &mut self,
        name: String,
        args: std::collections::BTreeMap<String, super::ArgSpec>,
        child_count: usize,
    ) -> molten::failures::Result<()> {
        let mut subcommands = std::collections::BTreeMap::new();
        for _ in 0..child_count {
            if subcommands.len() >= MAX_CONTRACT_SUBCOMMANDS {
                return Err(molten::failures::Failure::invalid_harness(format!(
                    "command `{name}` exceeds {MAX_CONTRACT_SUBCOMMANDS} subcommands bound"
                )));
            }
            let child = self.completed.pop().ok_or_else(|| {
                molten::failures::Failure::invalid_harness("internal contract introspection stack underflow")
            })?;
            subcommands.insert(child.name.clone(), child);
        }
        if self.completed.len() >= MAX_CONTRACT_TOTAL_COMMANDS {
            return Err(molten::failures::Failure::invalid_harness(format!(
                "command tree exceeds {MAX_CONTRACT_TOTAL_COMMANDS} total commands bound"
            )));
        }
        debug_assert!(!name.is_empty());
        debug_assert!(subcommands.len() <= MAX_CONTRACT_SUBCOMMANDS);
        self.completed.push(super::CommandSpec {
            name,
            args,
            subcommands,
        });
        Ok(())
    }
}

fn introspect_command(command: &clap::Command) -> molten::failures::Result<super::CommandSpec> {
    let mut walker = CommandIntrospector {
        stack: Vec::with_capacity(16),
        completed: Vec::with_capacity(16),
        visited_commands: 0,
    };
    walker.stack.push(IntrospectFrame::Enter { command, depth: 0 });

    while let Some(frame) = walker.stack.pop() {
        match frame {
            IntrospectFrame::Enter { command, depth } => walker.enter(command, depth)?,
            IntrospectFrame::Finish {
                name,
                args,
                child_count,
            } => walker.finish(name, args, child_count)?,
        }
    }

    debug_assert!(walker.stack.is_empty());
    debug_assert!(walker.visited_commands >= 1);
    walker.completed.pop().ok_or_else(|| {
        molten::failures::Failure::invalid_harness("internal contract introspection produced no command spec")
    })
}

fn arg_action_name(action: &clap::ArgAction) -> molten::failures::Result<&'static str> {
    match action {
        clap::ArgAction::Set => Ok("set"),
        clap::ArgAction::Append => Ok("append"),
        clap::ArgAction::SetTrue => Ok("set_true"),
        clap::ArgAction::SetFalse => Ok("set_false"),
        clap::ArgAction::Count => Ok("count"),
        clap::ArgAction::Help | clap::ArgAction::HelpShort | clap::ArgAction::HelpLong => Ok("help"),
        clap::ArgAction::Version => Ok("version"),
        unsupported => Err(molten::failures::Failure::invalid_harness(format!(
            "unsupported clap ArgAction variant in locked CLI contract: {unsupported:?}"
        ))),
    }
}
