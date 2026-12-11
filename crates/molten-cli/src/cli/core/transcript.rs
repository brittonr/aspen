pub(crate) mod command;
mod io;
mod ops;

pub(crate) type Command = command::Top;

pub(crate) fn run(command: Command) -> molten::failures::Result<()> {
    match command {
        command @ Command::Parse { .. } => ops::parse(command),
        command @ Command::Run { .. } => ops::run(command),
        command @ Command::Show { .. } => ops::show(command),
        command @ Command::Render { .. } => ops::render(command),
    }
}
