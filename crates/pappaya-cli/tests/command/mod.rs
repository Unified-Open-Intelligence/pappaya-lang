use std::process::Command;

const COLOUR_SWITCHES: [&str; 3] = ["NO_COLOR", "CLICOLOR_FORCE", "CLICOLOR"];

pub fn colourless(mut command: Command) -> Command {
    for switch in COLOUR_SWITCHES {
        command.env_remove(switch);
    }
    command
}

pub fn pappaya() -> Command {
    colourless(Command::new(env!("CARGO_BIN_EXE_pappaya")))
}
