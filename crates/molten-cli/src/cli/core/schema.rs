pub(crate) mod command;
mod io;
mod ops;

pub(crate) type Command = command::Top;

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        command @ Command::Identity { .. } => ops::identity(command),
        command @ Command::Alias { .. } => ops::alias(command),
        command @ Command::Compat { .. } => ops::compat(command),
        command @ Command::SearchFingerprint { .. } => ops::search_fingerprint(command),
    }
}
