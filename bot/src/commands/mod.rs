mod info;
mod meta;
mod setup;
mod verify;

use crate::types::Command;

pub fn commands() -> Vec<Command> {
    meta::commands()
        .into_iter()
        .chain(info::commands())
        .chain(setup::commands())
        .chain(verify::commands())
        .collect()
}
